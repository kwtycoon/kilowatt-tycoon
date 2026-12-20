//! Inbound CSMS actions. Protocol-only settings terminate here. Physical
//! controls must pass through the host and the authoritative Network.
use super::*;

impl Station {
    fn known_lead(&self, number: u64) -> bool {
        number >= 1 && number <= self.equipment.connectors.len() as u64
    }
    fn target_valid(&self, p: &Value) -> bool {
        let evse = p.get("evseId").or(p["evse"].get("id"));
        let lead = p.get("connectorId").or(p["evse"].get("connectorId"));
        evse.is_none_or(|v| v.as_u64() == Some(1))
            && lead.is_none_or(|v| {
                v.as_u64()
                    .is_some_and(|n| self.known_lead(n) || (self.version == Version::V16 && n == 0))
            })
    }
    fn reservation_key(&self, n: i64) -> String {
        format!("ocpp:{}:{n}", self.charger().serial)
    }
    fn reserve(&mut self, id: &str, p: &Value) {
        if !self.target_valid(p) {
            self.reply_status(id, "Rejected");
            return;
        }
        let tag = p["idTag"]
            .as_str()
            .or(p["idToken"]["idToken"].as_str())
            .unwrap_or("");
        let n = p["reservationId"].as_i64().or(p["id"].as_i64());
        let end = p.get("expiryDate").unwrap_or(&p["expiryDateTime"]);
        let (Some(n), Ok(date), Some(visit)) = (
            n,
            serde_json::from_value::<DateTime<Utc>>(end.clone()),
            self.bindings.get(tag),
        ) else {
            self.reply_status(id, "Rejected");
            return;
        };
        let reservation = Reservation {
            id: self.reservation_key(n),
            visit: visit.clone(),
            until: self.clock.tick_at(date),
        };
        let blocked = match self.status {
            ChargerStatus::Unavailable => Some("Unavailable"),
            ChargerStatus::Faulted => Some("Faulted"),
            ChargerStatus::Available => None,
            ChargerStatus::Reserved if self.reservation.as_ref() == Some(&reservation) => None,
            _ => Some("Occupied"),
        };
        if let Some(status) = blocked {
            self.reply_status(id, status);
            return;
        }
        self.submit(
            Operation::Reserve {
                charger: self.charger(),
                reservation,
            },
            Effect::Control { id: id.into() },
        );
    }
    pub(super) fn end_reservation(&mut self, id: &str, reason: ReservationEnd) {
        self.reservation = None;
        let Some(n) = id
            .strip_prefix(&format!("ocpp:{}:", self.charger().serial))
            .and_then(|s| s.parse::<i32>().ok())
        else {
            return;
        };
        match reason {
            ReservationEnd::Used => {
                if let Some(p) = self.plug.as_mut() {
                    p.reservation_id = Some(n)
                }
            }
            ReservationEnd::Expired if self.version == Version::V201 => {
                self.notify(
                    "ReservationStatusUpdate",
                    json!({"reservationId":n,"reservationUpdateStatus":"Expired"}),
                );
            }
            _ => {}
        }
    }
    fn unlock(&mut self, id: &str, p: &Value) {
        let lead = p["connectorId"].as_u64().unwrap_or(0);
        if !self.target_valid(p) || !self.known_lead(lead) {
            self.reply_status(
                id,
                if self.version == Version::V16 {
                    "NotSupported"
                } else {
                    "UnknownConnector"
                },
            );
            return;
        }
        if let Some(plug) = self
            .plug
            .as_ref()
            .filter(|p| u64::from(p.attempt.connector.number) == lead)
        {
            let attempt = plug.attempt;
            if self
                .transactions
                .get(&attempt.number)
                .is_some_and(|tx| tx.ending.is_none())
            {
                self.reply_status(
                    id,
                    if self.version == Version::V201 {
                        "OngoingAuthorizedTransaction"
                    } else {
                        "UnlockFailed"
                    },
                );
            } else {
                self.submit(
                    Operation::Unlock { attempt },
                    Effect::Unlock {
                        id: id.into(),
                        attempt,
                    },
                );
            }
        } else {
            self.reply_status(id, "Unlocked");
        }
    }
    fn trigger(&mut self, id: &str, p: &Value) {
        if !self.target_valid(p) {
            self.reply_status(id, "Rejected");
            return;
        }
        let lead = p["connectorId"]
            .as_u64()
            .or(p["evse"]["connectorId"].as_u64())
            .filter(|n| *n != 0)
            .map(|n| n as u32);
        let request = p["requestedMessage"].as_str().unwrap_or("");
        if self.link.registration != Registration::Accepted && request != "BootNotification" {
            self.reply_status(id, "Rejected");
            return;
        }
        match request {
            "BootNotification" => self.boot(true, false),
            "Heartbeat" => self.notify("Heartbeat", json!({})),
            "StatusNotification" => self.statuses(lead),
            "MeterValues" => self.sample("Trigger", lead),
            "TransactionEvent" => {
                let now = self.time();
                let Some(tx) = self
                    .transactions
                    .values_mut()
                    .find(|t| t.ending.is_none() && t.confirmed)
                else {
                    self.reply_status(id, "Rejected");
                    return;
                };
                let event = tx.event("Updated", "Trigger", tx.sequence, &now);
                tx.sequence += 1;
                self.notify(request, event);
            }
            "FirmwareStatusNotification"
            | "DiagnosticsStatusNotification"
            | "LogStatusNotification"
            | "PublishFirmwareStatusNotification" => {
                let status = self
                    .config
                    .statuses
                    .get(request)
                    .cloned()
                    .unwrap_or_else(|| json!({"status":"Idle"}));
                if self.version.validate(request, &status, false).is_err() {
                    self.reply_status(id, "Rejected");
                    return;
                }
                self.notify(request, status);
            }
            _ => {
                self.delegate(id, "TriggerMessage", p);
                return;
            }
        }
        self.reply_status(id, "Accepted");
    }
    pub(super) fn handle(&mut self, id: &str, action: &str, p: &Value) {
        let charger = self.charger();
        let control = Effect::Control { id: id.into() };
        match action {
            "RemoteStartTransaction" | "RequestStartTransaction" => self.remote_start(id, p),
            "RemoteStopTransaction" | "RequestStopTransaction" => self.remote_stop(id, p),
            "GetTransactionStatus" => {
                let specific = p.get("transactionId");
                let mut status = json!({"messagesInQueue":self.link.queue.iter().any(|c|
                    matches!(&c.frame,Frame::Call{action,payload,..} if action=="TransactionEvent" &&
                        specific.is_none_or(|n|*n==payload["transactionInfo"]["transactionId"])))});
                if let Some(n) = specific {
                    status["ongoingIndicator"] = json!(
                        self.transactions
                            .values()
                            .any(|t| t.matches(n, self.version) && t.ending.is_none())
                    );
                }
                self.reply(id, status);
            }
            "ChangeAvailability" if self.target_valid(p) => {
                let enabled = p.get("type").unwrap_or(&p["operationalStatus"]) == "Operative";
                self.submit(Operation::Availability { charger, enabled }, control);
            }
            "Reset" if self.target_valid(p) => {
                let mode = match (p["type"].as_str(), p.get("evseId").is_some()) {
                    (Some("Hard" | "Immediate"), false) => ResetMode::Immediate,
                    (Some("Soft"), false) => ResetMode::Soft,
                    (Some("OnIdle"), false) => ResetMode::OnIdle,
                    (Some("Immediate"), true) => ResetMode::EvseImmediate,
                    (Some("OnIdle"), true) => ResetMode::EvseOnIdle,
                    _ => return self.reply_status(id, "Rejected"),
                };
                self.submit(Operation::PowerCycle { charger, mode }, control);
            }
            "Reset" | "ChangeAvailability" => self.reply_status(id, "Rejected"),
            "UnlockConnector" => self.unlock(id, p),
            "ReserveNow" => self.reserve(id, p),
            "CancelReservation" => {
                if let Some(n) = p["reservationId"].as_i64() {
                    self.submit(
                        Operation::CancelReservation {
                            charger,
                            id: self.reservation_key(n),
                        },
                        control,
                    );
                } else {
                    self.reply_status(id, "Rejected");
                }
            }
            "SetChargingProfile"
            | "ClearChargingProfile"
            | "GetCompositeSchedule"
            | "GetChargingProfiles" => self.profile_request(id, action, p),
            "GetConfiguration"
            | "ChangeConfiguration"
            | "GetVariables"
            | "SetVariables"
            | "GetBaseReport"
            | "GetReport" => self.configure(id, action, p),
            "ClearCache" => {
                self.config.clear_cache();
                self.reply_status(id, "Accepted");
            }
            "SendLocalList" => {
                let status = self.config.update_list(p);
                self.reply_status(id, status);
            }
            "GetLocalListVersion" => {
                let n = self.config.list_version;
                self.reply(
                    id,
                    if self.version == Version::V16 {
                        json!({"listVersion":n})
                    } else {
                        json!({"versionNumber":n})
                    },
                );
            }
            "TriggerMessage" => self.trigger(id, p),
            // Transport, firmware, vendor and device capabilities can only
            // be fulfilled by the integrating host. No implicit success.
            _ => self.delegate(id, action, p),
        }
    }
}
