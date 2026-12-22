//! Authorization and charging are separate transitions. The engine owns
//! contact and session identity. OCPP transaction IDs never target equipment.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Plug {
    pub attempt: AttemptId,
    pub visit: String,
    pub token: Value,
    pub awaiting: bool,
    pub remote: bool,
    pub remote_start_id: Option<i32>,
    pub reservation_id: Option<i32>,
    pub finished: bool,
    /// The car's battery. It is only known once charging begins.
    #[serde(default)]
    pub soc_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Transaction {
    pub attempt: AttemptId,
    pub session: Option<SessionId>,
    pub opened: u64,
    pub token: Value,
    pub local_id: String,
    pub central_id: Option<i32>,
    pub confirmed: bool,
    pub sequence: u32,
    pub remote_stop: bool,
    pub meter: f64,
    pub last_sample: u64,
    pub ended: bool,
}

impl Transaction {
    /// Its readings count. A charger that admits drivers by itself starts
    /// before the central system has confirmed the transaction.
    pub(super) fn running(&self) -> bool {
        !self.ended && (self.confirmed || self.session.is_some())
    }
    pub(super) fn matches(&self, id: &Value, version: Version) -> bool {
        match version {
            Version::V16 => self
                .central_id
                .is_some_and(|t| id.as_i64() == Some(i64::from(t))),
            Version::V201 => id.as_str() == Some(&self.local_id),
        }
    }
}

impl Station {
    pub(super) fn valid_tag(&self, tag: &str) -> bool {
        !tag.trim().is_empty()
            && !tag.chars().any(char::is_control)
            && tag.chars().count() <= if self.version == Version::V16 { 20 } else { 36 }
    }
    fn plug_in(&mut self, attempt: AttemptId, visit: &str, vehicle: Option<&str>) {
        let tag = self
            .bindings
            .iter()
            .find(|(_, v)| *v == visit)
            .map(|(tag, _)| tag.clone())
            .or_else(|| {
                vehicle
                    .map(|v| format!("VID:{v}"))
                    .filter(|tag| self.valid_tag(tag))
            })
            .or_else(|| self.valid_tag(visit).then(|| visit.to_string()))
            .unwrap_or_else(|| format!("KWT-{:x}", attempt.number));
        self.plug = Some(Plug {
            attempt,
            visit: visit.into(),
            token: json!({"idToken":tag,"type":"Local"}),
            awaiting: false,
            remote: false,
            remote_start_id: None,
            reservation_id: None,
            finished: false,
            soc_percent: None,
        });
    }

    pub(super) fn transaction_event(&mut self, event: &Transition, later: &[NetworkEvent]) {
        use Transition::*;
        match event {
            VehicleConnected {
                attempt,
                visit,
                vehicle_id,
            } => self.plug_in(*attempt, visit, vehicle_id.as_deref()),
            AuthorizationRequested { attempt, .. } => {
                if let Some(plug) = self.plug.as_mut().filter(|p| p.attempt == *attempt) {
                    plug.awaiting = true;
                    if self.admission == Admission::Central {
                        self.authorize();
                    }
                }
            }
            AuthorizationDecided { attempt, allow } => {
                if let Some(plug) = self.plug.as_mut().filter(|p| p.attempt == *attempt) {
                    plug.awaiting = false;
                    if !*allow {
                        self.finish(attempt.number, "DeAuthorized");
                    }
                }
            }
            ChargingStarted {
                session,
                attempt,
                opening_wh,
                soc_percent,
                ..
            } => {
                self.meter_wh = *opening_wh;
                self.read_battery(*soc_percent);
                // An external controller (e.g. OCPI) may have authorized it.
                if !self.transactions.contains_key(&attempt.number) {
                    self.begin();
                }
                if let Some(tx) = self.transactions.get_mut(&attempt.number) {
                    tx.session = Some(*session);
                }
            }
            MeterUpdated(reading) => {
                self.meter_wh = reading.meter_wh;
                self.power_kw = reading.power_kw;
                self.read_battery(reading.soc_percent);
                if let Some(tx) = self.transactions.get_mut(&reading.attempt.number) {
                    tx.meter = reading.meter_wh;
                }
            }
            ChargingSuspended { .. } => {
                self.power_kw = 0.;
                if self.version == Version::V201 {
                    self.state_change("SuspendedEVSE");
                }
            }
            ChargingResumed { .. } => {
                if self.version == Version::V201 {
                    self.state_change("Charging");
                }
            }
            ChargingStopped {
                reading,
                interrupted,
                remote,
                ..
            } => {
                self.meter_wh = reading.meter_wh;
                self.power_kw = 0.;
                self.read_battery(reading.soc_percent);
                let n = reading.attempt.number;
                let mut reason = if *interrupted { "Other" } else { "Local" };
                let mut fault = interrupted.then(|| self.fault_stop(later)).flatten();
                if let Some(tx) = self.transactions.get_mut(&n) {
                    tx.meter = reading.meter_wh;
                    if tx.remote_stop || *remote {
                        reason = "Remote";
                        fault = None;
                    }
                }
                self.end(n, reason, fault);
            }
            VehicleDisconnected(contact) => {
                let n = contact.attempt.number;
                self.finish(n, "EVDisconnected");
                self.commands.cancel_queued(
                    |e| matches!(e,Effect::Admission{attempt,..} if *attempt==contact.attempt),
                );
                if self
                    .plug
                    .as_ref()
                    .is_some_and(|p| p.attempt == contact.attempt)
                {
                    self.plug = None;
                }
                let ids: Vec<_> = self
                    .unlocks
                    .iter()
                    .filter_map(|(id, a)| (*a == contact.attempt).then_some(id.clone()))
                    .collect();
                for id in ids {
                    self.unlocks.remove(&id);
                    self.reply_status(&id, "Unlocked");
                }
            }
            _ => {}
        }
    }
    fn authorize(&mut self) {
        let Some(plug) = &self.plug else { return };
        // Without its network the charger takes no new driver, not even one
        // on its local list or in its cache.
        if self.link.lost {
            self.decide(plug.attempt.number, false);
            return;
        }
        if let Some(allow) = self.config.local(&plug.token, self.clock.now()) {
            if allow {
                self.begin();
            } else {
                self.decide(plug.attempt.number, false);
            }
            return;
        }
        let payload = match self.version {
            Version::V16 => json!({"idTag":plug.token["idToken"]}),
            Version::V201 => json!({"idToken":plug.token}),
        };
        self.enqueue("Authorize", payload, Origin::Authorize(plug.attempt.number));
    }
    pub(super) fn authorized(&mut self, n: u64, result: Option<&Value>) {
        let Some(plug) = self
            .plug
            .as_ref()
            .filter(|p| p.attempt.number == n && p.awaiting)
        else {
            return;
        };
        if self.transactions.contains_key(&n) {
            return;
        }
        let info = result.and_then(|r| r.get("idTagInfo").or_else(|| r.get("idTokenInfo")));
        if let Some(info) = info {
            self.config.cache(&plug.token, info);
        }
        if info.is_some_and(|i| i["status"] == "Accepted") {
            self.begin();
        } else {
            self.decide(n, false);
        }
    }
    fn decide(&mut self, n: u64, allow: bool) {
        let Some(p) = self
            .plug
            .as_ref()
            .filter(|p| p.attempt.number == n && p.awaiting)
        else {
            return;
        };
        let attempt = p.attempt;
        self.submit(
            Operation::Authorize {
                attempt,
                visit: p.visit.clone(),
                allow,
            },
            Effect::Admission { attempt, allow },
        );
    }
    fn begin(&mut self) {
        let Some(p) = &self.plug else { return };
        let n = p.attempt.number;
        if self.transactions.contains_key(&n) || p.finished {
            return;
        }
        let lead = p.attempt.connector.number;
        // Station-scoped, deterministic and <= 36 characters. 1.6 always
        // uses the central transaction number from StartTransaction.conf.
        let id = format!("{:x}-{:x}", self.charger().serial, n);
        let tx = Transaction {
            attempt: p.attempt,
            opened: self.clock.tick,
            local_id: id,
            central_id: None,
            token: p.token.clone(),
            session: None,
            confirmed: false,
            sequence: 1,
            remote_stop: false,
            meter: self.meter_wh,
            last_sample: self.clock.tick,
            ended: false,
        };
        let (action, mut payload) = match self.version {
            Version::V16 => (
                "StartTransaction",
                json!({"connectorId":lead,"idTag":p.token["idToken"],
                "meterStart":register(self.meter_wh),"timestamp":self.time()}),
            ),
            Version::V201 => {
                let mut value = tx.event(
                    "Started",
                    if p.remote {
                        "RemoteStart"
                    } else {
                        "Authorized"
                    },
                    0,
                    &self.time(),
                );
                value["idToken"] = p.token.clone();
                value["meterValue"] = json!([sample(
                    Version::V201,
                    &self.time(),
                    self.meter_wh,
                    None,
                    p.soc_percent,
                    "Transaction.Begin"
                )]);
                if let Some(remote_id) = p.remote_start_id {
                    value["transactionInfo"]["remoteStartId"] = json!(remote_id);
                }
                ("TransactionEvent", value)
            }
        };
        if let Some(reservation) = p.reservation_id {
            payload["reservationId"] = json!(reservation);
        }
        self.transactions.insert(n, tx);
        self.enqueue(action, payload, Origin::Start(n));
    }
    pub(super) fn started(&mut self, n: u64, result: Option<&Value>) {
        let Some(tx) = self.transactions.get_mut(&n) else {
            return;
        };
        let Some(reply) = result else {
            self.link.queue.retain(|call| !call.follows(n));
            self.transactions.remove(&n);
            self.profiles.retire(n);
            self.decide(n, false);
            return;
        };
        if self.version == Version::V16 {
            tx.central_id = reply["transactionId"]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok());
            // The rest of the visit may already be waiting for this number.
            for call in self.link.queue.iter_mut().filter(|c| c.follows(n)) {
                if let Frame::Call { payload, .. } = &mut call.frame {
                    payload["transactionId"] = json!(tx.central_id);
                }
            }
        }
        tx.confirmed = true;
        let info = reply.get("idTagInfo").or_else(|| reply.get("idTokenInfo"));
        if let Some(info) = info {
            self.config.cache(&tx.token, info);
        }
        let accepted = info.is_none_or(|i| i["status"] == "Accepted");
        if tx.ended {
            return;
        }
        if let Some(session) = tx.session {
            if !accepted {
                self.submit(Operation::Stop { session }, Effect::Revoked);
            }
        } else {
            self.decide(n, accepted);
            if !accepted {
                self.finish(n, "DeAuthorized");
            }
        }
    }
    fn read_battery(&mut self, percent: Option<u8>) {
        if let Some(plug) = &mut self.plug {
            plug.soc_percent = percent;
        }
    }
    pub(super) fn finish(&mut self, n: u64, reason: &str) {
        self.end(n, reason, None);
    }
    /// `fault` is the 2.0.1 reason if a fault ended the charge. OCPP 1.6 has
    /// no reason of its own for one.
    fn end(&mut self, n: u64, reason: &str, fault: Option<&str>) {
        self.profiles.retire(n);
        let mut soc_percent = None;
        if let Some(p) = self.plug.as_mut().filter(|p| p.attempt.number == n) {
            p.finished = true;
            soc_percent = p.soc_percent;
        }
        // Unsent requests for a refused contact must not become a fresh
        // remote transaction after reconnect. A CALL already handed off is
        // ambiguous and still needs its original reply. An externally admitted
        // physical session must keep its start even if the link was offline.
        self.link
            .queue
            .retain(|c| !matches!(c.origin, Origin::Authorize(a) if a == n));
        let at = self.time();
        let Some(tx) = self.transactions.get_mut(&n) else {
            return;
        };
        if tx.session.is_none()
            && let Some(index) = self
                .link
                .queue
                .iter()
                .position(|c| !c.sent && matches!(c.origin, Origin::Start(a) if a == n))
        {
            self.link.queue.remove(index);
            self.transactions.remove(&n);
            return;
        }
        if std::mem::replace(&mut tx.ended, true) {
            return;
        }
        let (action, payload) = match self.version {
            Version::V16 => (
                "StopTransaction",
                json!({"transactionId":tx.central_id,"meterStop":register(tx.meter),
                "timestamp":at,"reason":reason,"idTag":tx.token["idToken"]}),
            ),
            Version::V201 => {
                let trigger = match reason {
                    _ if fault.is_some() => "AbnormalCondition",
                    "Remote" => "RemoteStop",
                    "ImmediateReset" => "ResetCommand",
                    "PowerLoss" => "AbnormalCondition",
                    "EVDisconnected" => "EVDeparted",
                    "DeAuthorized" => "Deauthorized",
                    _ => "ChargingStateChanged",
                };
                let mut value = tx.event("Ended", trigger, tx.sequence, &at);
                value["transactionInfo"]["stoppedReason"] = json!(fault.unwrap_or(reason));
                value["meterValue"] = json!([sample(
                    Version::V201,
                    &at,
                    tx.meter,
                    None,
                    soc_percent,
                    "Transaction.End"
                )]);
                ("TransactionEvent", value)
            }
        };
        self.enqueue(action, payload, Origin::End(n));
    }
    pub(super) fn remote_start(&mut self, id: &str, p: &Value) {
        let scope = p["evseId"].as_u64().or(p["connectorId"].as_u64());
        let Some(plug) = self.plug.as_ref().filter(|p| {
            p.awaiting
                && !p.remote
                && !p.finished
                && !self.transactions.contains_key(&p.attempt.number)
        }) else {
            self.reply_status(id, "Rejected");
            return;
        };
        let tag = p["idTag"]
            .as_str()
            .or(p["idToken"]["idToken"].as_str())
            .unwrap_or("");
        if scope.is_some_and(|n| n != u64::from(self.selected_scope()))
            || !self.valid_tag(tag)
            || self
                .bindings
                .get(tag)
                .is_some_and(|visit| visit != &plug.visit)
            || self
                .link
                .waiting
                .as_ref()
                .is_some_and(|c| matches!(c.origin,Origin::Authorize(n) if n==plug.attempt.number))
        {
            self.reply_status(id, "Rejected");
            return;
        }
        if let Some(profile) = p.get("chargingProfile") {
            let Ok(next) = self.add_profile(profile, self.selected_scope(), true) else {
                self.reply_status(id, "Rejected");
                return;
            };
            if self
                .commands
                .contexts()
                .any(|p| matches!(p, Effect::Profile { .. }))
            {
                self.reply_status(id, "Rejected");
                return;
            }
            self.profiles = next;
        }
        let plug = self.plug.as_mut().unwrap();
        self.link
            .queue
            .retain(|c| !matches!(c.origin,Origin::Authorize(n) if n==plug.attempt.number));
        plug.remote = true;
        plug.remote_start_id = p["remoteStartId"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok());
        plug.token = p
            .get("idToken")
            .cloned()
            .unwrap_or_else(|| json!({"idToken":tag,"type":"Local"}));
        self.reply_status(id, "Accepted");
        if self.config.remote_auth {
            self.authorize();
        } else {
            self.begin();
        }
        self.refresh_limit();
    }
    pub(super) fn remote_stop(&mut self, id: &str, p: &Value) {
        let target = self
            .transactions
            .values()
            .find(|tx| !tx.ended && tx.matches(&p["transactionId"], self.version));
        if let Some(tx) = target
            && let Some(session) = tx.session
        {
            self.submit(
                Operation::Stop { session },
                Effect::Stop {
                    id: id.into(),
                    attempt: tx.attempt,
                },
            );
        } else {
            self.reply_status(id, "Rejected");
        }
    }
}
