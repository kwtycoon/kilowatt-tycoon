//! One registered endpoint per installation, even if its EVSE has multiple
//! leads. Nothing here opens a connection or invents a peer response.
use super::*;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Registration {
    #[default]
    Unregistered,
    Pending,
    Accepted,
    Rejected,
}

/// Choose one admission authority per supervised charger. With External,
/// OCPI or the game may admit a driver. Both modes report the real session.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcppAdmission"))]
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Admission {
    #[default]
    Central,
    External,
}

/// Why a station can't use a connection. Close the socket with it and
/// log it. Only the first that applies counts, in this order.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum OfflineReason {
    /// Sold or removed. It never comes back.
    Retired,
    /// No power at the controller, from a breaker or a site outage. It
    /// registers afresh when power returns.
    PowerOff,
    /// A controlled reset. It registers afresh once it is back.
    Restarting,
    /// Powered, but no radio link or no internet. It keeps its registration.
    LinkLost,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Effect {
    Revoked,
    Admission {
        attempt: AttemptId,
        allow: bool,
    },
    Control {
        id: String,
    },
    Unlock {
        id: String,
        attempt: AttemptId,
    },
    Stop {
        id: String,
        attempt: AttemptId,
    },
    Profile {
        kw: Option<f32>,
        change: Option<(String, Profiles)>,
    },
}

/// Correlation survives extraction and checkpoints. Handed-off messages
/// belong to the host until a response or explicit failure is supplied.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Origin {
    Boot,
    Heartbeat,
    Authorize(u64),
    Start(u64),
    /// A reading or a change of state between a start and its end.
    Update(u64),
    End(u64),
    Notify,
    Host,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Call {
    pub frame: Frame,
    pub origin: Origin,
    /// Already handed to the host once, so the central system may know it.
    pub sent: bool,
}

impl Call {
    /// Only worth sending while it is current. Never kept for later.
    fn momentary(&self) -> bool {
        matches!(&self.frame, Frame::Call { action, .. }
            if action == "Heartbeat" || action == "StatusNotification")
    }
    /// Reports what happened after the start of transaction `n`.
    pub(super) fn follows(&self, n: u64) -> bool {
        matches!(self.origin, Origin::Update(a) | Origin::End(a) if a == n)
    }
    /// OCPP 2.0.1 marks what happened without a connection, and what was
    /// still waiting when the connection was lost.
    fn mark_offline(&mut self) {
        if let Frame::Call {
            action, payload, ..
        } = &mut self.frame
            && action == "TransactionEvent"
        {
            payload["offline"] = json!(true);
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Link {
    /// The host's socket is open.
    pub online: bool,
    /// The charger has no radio link or the site has no internet.
    pub lost: bool,
    /// How often the stored readings were thinned out in this outage.
    pub thinned: u32,
    pub registration: Registration,
    pub due: u64,
    pub sequence: u64,
    pub waiting: Option<Call>,
    pub queue: VecDeque<Call>,
    pub replies: Vec<Frame>,
    pub inbound: BTreeMap<String, String>,
    pub answered: VecDeque<Frame>,
    pub host_requests: Vec<Frame>,
    pub pending_host: BTreeMap<String, String>,
    pub host_results: Vec<Frame>,
}

impl Link {
    /// The charger lost its radio link or its power. No socket survives
    /// that, whether or not the host has noticed yet, and no answer gets
    /// through any more, in either direction. The central system has to ask
    /// again. The station repeats its open call under the same ID, before
    /// anything newer. Only a registration goes first, because nothing else
    /// may leave without it.
    fn cut_off(&mut self) {
        self.replies.clear();
        self.inbound.clear();
        if let Some(call) = self.waiting.take() {
            let boots = self.queue.iter();
            let boots = boots.take_while(|c| matches!(c.origin, Origin::Boot));
            self.queue.insert(boots.count(), call);
        }
        self.queue.retain(|call| !call.momentary());
        self.queue.iter_mut().for_each(Call::mark_offline);
    }
    /// A restart registers, authorizes and reports its status afresh.
    /// Everything else still has to arrive.
    fn restart(&mut self) {
        self.registration = Registration::Unregistered;
        self.queue.retain(|call| {
            !call.momentary() && !matches!(call.origin, Origin::Boot | Origin::Authorize(_))
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Supply {
    Live,
    Off,
    /// The controller restarts and isn't back before this tick.
    Resetting {
        until: u64,
    },
}

/// The fault last reported in an OCPP 2.0.1 NotifyEvent.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Alert {
    pub fault: FaultType,
    pub event_id: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Station {
    supply: Supply,
    pub(super) version: Version,
    pub(super) clock: Timeline,
    pub(super) equipment: InstalledCharger,
    pub(super) retired: bool,
    pub(super) status: ChargerStatus,
    pub(super) fault: Option<FaultType>,
    #[serde(default)]
    pub(super) hardware: Option<HardwareReason>,
    /// What the central system was last told about the fault.
    #[serde(default)]
    pub(super) alert: Option<Alert>,
    /// The hardware reason last reported in an OCPP 2.0.1 NotifyEvent.
    #[serde(default)]
    pub(super) hardware_alert: Option<HardwareReason>,
    #[serde(default)]
    pub(super) event_ids: u32,
    pub(super) meter_wh: f64,
    pub(super) power_kw: f32,
    pub(super) link: Link,
    pub(super) config: Configuration,
    pub(super) admission: Admission,
    pub(super) plug: Option<Plug>,
    pub(super) transactions: BTreeMap<u64, Transaction>,
    pub(super) profiles: Profiles,
    pub(super) applied: Option<f32>,
    /// Limits from everyone else, read from the simulation at each sync.
    #[serde(skip)]
    pub(super) others: Vec<PowerConstraint>,
    #[serde(default)]
    pub(super) reported_limit: Option<f32>,
    pub(super) commands: Commands<Effect>,
    pub(super) unlocks: BTreeMap<String, AttemptId>,
    pub(super) bindings: BTreeMap<String, String>,
    pub(super) reservation: Option<Reservation>,
}

impl Station {
    /// Provision before the first vehicle arrives. For an existing
    /// transaction use restore so its original CSMS mapping is preserved.
    pub fn new(
        network: &Network,
        charger: ChargerId,
        version: Version,
        epoch: DateTime<Utc>,
    ) -> Result<Self, String> {
        let outlet = network.outlet(charger).ok_or("unknown charger")?;
        Self::attach(outlet, Timeline::new(network, epoch)?, version)
    }
    /// The same station for a host without a [`Network`]. The outlet has to
    /// be as it was at the timeline's cursor. Pass everything that happens
    /// afterwards to [`Self::limited`] and [`Self::observe`].
    pub fn attach(outlet: &Outlet, clock: Timeline, version: Version) -> Result<Self, String> {
        if outlet.contact.is_some() || outlet.constraints.contains_key("ocpp") {
            return Err("existing OCPP state or contact requires a matching checkpoint".into());
        }
        Ok(Self {
            version,
            clock,
            equipment: outlet.equipment(),
            retired: false,
            supply: if outlet.controller_powered() {
                Supply::Live
            } else {
                Supply::Off
            },
            status: outlet.status,
            fault: outlet.active_fault,
            hardware: outlet.hardware,
            alert: None,
            hardware_alert: None,
            event_ids: 0,
            meter_wh: outlet.wh,
            power_kw: outlet.kw,
            link: Link {
                lost: outlet.offline,
                ..Default::default()
            },
            config: Configuration::default(),
            admission: Admission::Central,
            plug: None,
            transactions: BTreeMap::new(),
            profiles: Profiles::default(),
            applied: None,
            others: outlet.limits_except("ocpp").collect(),
            reported_limit: None,
            commands: Commands::default(),
            unlocks: BTreeMap::new(),
            bindings: BTreeMap::new(),
            reservation: outlet.reservation.clone(),
        })
    }
    pub fn network_id(&self) -> &kwt_server::NetworkId {
        &self.clock.network_id
    }
    pub fn charger(&self) -> ChargerId {
        self.equipment.id
    }
    pub fn version(&self) -> Version {
        self.version
    }
    /// Power at the station controller, independent of the transport.
    pub fn powered(&self) -> bool {
        self.supply == Supply::Live
    }
    /// Whether the station can use a connection. Keep its socket open exactly
    /// as long as this holds. It needs power and a link to the internet. A
    /// controlled reset or a sale still finishes what it can on the open one.
    pub fn reachable(&self) -> bool {
        let link = &self.link;
        let open = !link.replies.is_empty() || link.waiting.is_some() || self.ready();
        match self.supply {
            Supply::Live if !self.retired => !link.lost,
            Supply::Live => self.online() && open,
            // The host can pass on the result of the reset a little later.
            // The connection always closes before the charger is back.
            Supply::Resetting { until } => {
                let open = open || link.inbound.values().any(|action| action == "Reset");
                self.online() && open && self.clock.tick + 1 < until
            }
            Supply::Off => false,
        }
    }
    /// Why [`Self::reachable`] is false, or `None` while it holds.
    pub fn offline_reason(&self) -> Option<OfflineReason> {
        if self.reachable() {
            return None;
        }
        Some(match self.supply {
            _ if self.retired => OfflineReason::Retired,
            Supply::Off => OfflineReason::PowerOff,
            Supply::Resetting { .. } => OfflineReason::Restarting,
            Supply::Live => OfflineReason::LinkLost,
        })
    }
    /// The socket is open and the charger can use it.
    pub(super) fn online(&self) -> bool {
        self.link.online && !self.link.lost
    }
    pub fn registration(&self) -> Registration {
        self.link.registration
    }
    pub fn cursor(&self) -> u64 {
        self.clock.cursor
    }
    pub fn is_retired(&self) -> bool {
        self.retired
    }
    pub fn set_admission(&mut self, mode: Admission) {
        self.admission = mode;
    }
    /// Map an external identifier to a known simulation visit for reservations.
    pub fn bind_token(&mut self, token: &str, visit: &str) -> Result<(), String> {
        if !self.valid_tag(token) || visit.trim().is_empty() {
            return Err("invalid token or visit".into());
        }
        self.bindings.insert(token.into(), visit.into());
        Ok(())
    }
    pub fn unbind_token(&mut self, token: &str) {
        self.bindings.remove(token);
    }
    pub(super) fn valid_scope(&self, n: u32) -> bool {
        match self.version {
            Version::V16 => n as usize <= self.equipment.connectors.len(),
            Version::V201 => n <= 1,
        }
    }
    fn time_at(&self, tick: u64) -> String {
        self.clock
            .at(tick)
            .to_rfc3339_opts(SecondsFormat::Millis, true)
    }
    pub(super) fn time(&self) -> String {
        self.time_at(self.clock.tick)
    }
    pub(super) fn voltage(&self) -> f32 {
        self.equipment.nominal_voltage() as f32
    }
    pub fn connected(&mut self) {
        if self.link.online || self.retired {
            return;
        }
        self.link.online = true;
        // A message ID of 1.6 only counts on one connection. The central
        // system can number its calls from the start again.
        if self.version == Version::V16 {
            self.link.replies.clear();
            self.link.inbound.clear();
            self.link.answered.clear();
        }
        self.statuses(None);
        self.advance();
    }
    pub fn disconnected(&mut self) {
        // No new registration on a simple socket reconnect. An ambiguous
        // in-flight CALL can still be completed by its original message ID.
        self.link.online = false;
        self.link.queue.iter_mut().for_each(Call::mark_offline);
    }
    fn link_changed(&mut self, online: bool) {
        self.link.lost = !online;
        if online {
            self.statuses(None);
        } else {
            self.link.cut_off();
        }
    }
    pub fn sync(&mut self, network: &Network) -> Result<(), String> {
        let batch = self.clock.read(network)?;
        self.read_limits(network);
        self.observe(&batch, network.tick)
    }
    /// The limits from everyone else. Set them before observing a batch.
    pub fn limited(&mut self, outlet: &Outlet) {
        self.others = outlet.limits_except("ocpp").collect();
    }
    pub(super) fn read_limits(&mut self, network: &Network) {
        self.others = network
            .outlet(self.charger())
            .map(|outlet| outlet.limits_except("ocpp").collect())
            .unwrap_or_default();
    }
    /// Only full, contiguous batches are accepted. Each call is timestamped
    /// at its simulation event, regardless of the host's polling interval.
    pub fn observe(&mut self, batch: &EventBatch, tick: u64) -> Result<(), String> {
        let mut from = self.clock.tick;
        if !self.clock.accept(batch, tick)? {
            return Ok(());
        }
        for (k, record) in batch.events.iter().enumerate() {
            if record.event.charger() != Some(self.charger()) {
                continue;
            }
            if record.tick > from {
                self.sample_periodic(from, record.tick - 1);
                from = record.tick;
            }
            self.clock.tick = record.tick;
            let later = &batch.events[k + 1..];
            use Transition::*;
            match &record.event {
                ChargerRemoved { .. } => {
                    self.retired = true;
                    self.status = ChargerStatus::Unavailable;
                    self.statuses(None);
                }
                ChargerInstalled(equipment) => self.equipment = equipment.clone(),
                ChargerStatusChanged { status, .. } => {
                    self.status = *status;
                    self.statuses(None);
                }
                FaultRaised { fault, .. } => {
                    self.fault = Some(*fault);
                    self.fault_changed(later);
                }
                FaultCleared { .. } => {
                    self.fault = None;
                    self.fault_changed(later);
                }
                HardwareChanged { hardware, .. } => {
                    self.hardware = *hardware;
                    self.fault_changed(later);
                }
                ReservationCreated { reservation, .. } => {
                    self.reservation = Some(reservation.clone())
                }
                ReservationEnded { id, reason, .. } => self.end_reservation(id, *reason),
                ChargerPowerChanged { powered, reset, .. } => self.power_changed(*powered, *reset),
                ChargerLinkChanged { online, .. } => self.link_changed(*online),
                ChargerReset { .. } => self.reboot(),
                _ => self.transaction_event(&record.event, later),
            }
        }
        self.sample_periodic(from, tick);
        self.clock.tick = tick;
        self.advance();
        Ok(())
    }
    /// A fault can change while the status stays the same, for example a
    /// payment fault while a car charges. Report it unless a status or
    /// another fault change follows at the same moment and reports it.
    fn fault_changed(&mut self, later: &[NetworkEvent]) {
        let reported = self.simultaneous(later).any(|event| {
            matches!(
                event,
                Transition::ChargerStatusChanged { .. }
                    | Transition::FaultRaised { .. }
                    | Transition::FaultCleared { .. }
                    | Transition::HardwareChanged { .. }
            )
        });
        if !reported {
            self.statuses(None);
        }
    }
    /// What else happens to this charger at the present moment.
    fn simultaneous<'a>(
        &self,
        later: &'a [NetworkEvent],
    ) -> impl Iterator<Item = &'a Transition> + use<'a> {
        let (tick, charger) = (self.clock.tick, self.charger());
        later
            .iter()
            .take_while(move |r| r.tick == tick)
            .map(|r| &r.event)
            .filter(move |event| event.charger() == Some(charger))
    }
    /// The 2.0.1 stoppedReason if a fault interrupted the charge. The meter
    /// closes first, so the fault itself may still follow in the batch.
    pub(super) fn fault_stop(&self, later: &[NetworkEvent]) -> Option<&'static str> {
        let known = [self.fault.map(Cause::from), self.hardware.map(Cause::from)];
        let raised = self.simultaneous(later).filter_map(|event| match event {
            Transition::FaultRaised { fault, .. } => Some((*fault).into()),
            Transition::HardwareChanged { hardware, .. } => hardware.map(Cause::from),
            _ => None,
        });
        known
            .into_iter()
            .flatten()
            .chain(raised)
            .find_map(|cause| faults::codes(cause).stopped_reason)
    }
    fn advance(&mut self) {
        self.refresh_limit();
        self.report_other_limit();
        if self.retired || !self.powered() || !self.online() || self.clock.tick < self.link.due {
            return;
        }
        if self.link.registration != Registration::Accepted {
            if !self.pending("BootNotification") {
                self.boot(false, false);
            }
        } else if !self.pending("Heartbeat") {
            self.enqueue("Heartbeat", json!({}), Origin::Heartbeat);
        }
    }
    pub(super) fn pending(&self, action: &str) -> bool {
        self.link
            .waiting
            .iter()
            .chain(self.link.queue.iter())
            .any(|call| matches!(&call.frame, Frame::Call{action:a,..} if a==action))
    }
    fn power_changed(&mut self, powered: bool, reset: Option<ResetMode>) {
        let evse_only = reset.is_some_and(ResetMode::evse_only);
        if powered {
            if !evse_only {
                // A controlled reset closes its connection only now.
                self.link.cut_off();
                self.link.restart();
                self.supply = Supply::Live;
                self.link.due = self.clock.tick;
                self.boot(false, reset.is_some());
            }
            return;
        }
        self.power_kw = 0.;
        if let Some(plug) = &self.plug {
            let reason = match (reset, self.version) {
                (None, _) => "PowerLoss",
                (Some(ResetMode::Soft), Version::V16) => "SoftReset",
                (Some(_), Version::V16) => "HardReset",
                (Some(_), Version::V201) => "ImmediateReset",
            };
            self.finish(plug.attempt.number, reason);
        }
        if evse_only {
            return;
        }
        if reset.is_some() {
            // Its reply, the open call and the final meter can still go out.
            let until = self.clock.tick + reset.map_or(RESTART_TICKS, ResetMode::ticks);
            self.supply = Supply::Resetting { until };
        } else {
            self.supply = Supply::Off;
            self.link.cut_off();
        }
        self.link.restart();
    }

    pub(super) fn reboot(&mut self) {
        self.link.registration = Registration::Unregistered;
        self.link.due = self.clock.tick;
        if !self.pending("BootNotification") {
            self.boot(false, true);
        }
    }
    pub(super) fn boot(&mut self, trigger: bool, reset: bool) {
        let serial = format!("{}-{}", self.charger().location.0, self.charger().serial);
        let model = self.equipment.model();
        let boot = match self.version {
            Version::V16 => {
                json!({"chargePointVendor":"Kilowatt Tycoon","chargePointModel":model,"chargePointSerialNumber":serial})
            }
            Version::V201 => {
                json!({"reason":if trigger {"Triggered"}else if reset {"RemoteReset"}else{"PowerUp"},
                "chargingStation":{"model":model,"vendorName":"Kilowatt Tycoon","serialNumber":serial}})
            }
        };
        self.enqueue("BootNotification", boot, Origin::Boot);
    }
    fn schedule_heartbeat(&mut self) {
        self.link.due = self
            .clock
            .tick
            .saturating_add(u64::from(self.config.heartbeat) * HZ);
    }
    fn boot_result(&mut self, payload: Option<&Value>) {
        // A charger that is restarting registers again afterwards.
        if !self.powered() {
            return;
        }
        let reply = payload.unwrap_or(&Value::Null);
        self.config.heartbeat = reply["interval"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n != 0)
            .unwrap_or(60);
        self.schedule_heartbeat();
        self.link.registration = match reply["status"].as_str() {
            Some("Accepted") => Registration::Accepted,
            Some("Pending") => Registration::Pending,
            _ => Registration::Rejected,
        };
        if self.link.registration == Registration::Accepted {
            self.statuses(None);
        }
    }
    pub(super) fn enqueue(&mut self, action: &str, payload: Value, origin: Origin) -> String {
        self.link.sequence += 1;
        let id = self.link.sequence.to_string();
        let mut call = Call {
            frame: Frame::Call {
                id: id.clone(),
                action: action.to_string(),
                payload,
            },
            origin,
            sent: false,
        };
        if !self.online() {
            call.mark_offline();
        }
        if matches!(call.origin, Origin::Boot) {
            self.link.queue.push_front(call)
        } else {
            self.link.queue.push_back(call)
        }
        id
    }
    pub(super) fn notify(&mut self, action: &str, payload: Value) {
        self.enqueue(action, payload, Origin::Notify);
    }
    /// Host-owned instrumentation and facilities, e.g. signed certificates,
    /// status changes and vendor messages. The adapter owns the lifecycle.
    pub fn send(&mut self, action: impl AsRef<str>, payload: Value) -> Result<String, String> {
        let action = action.as_ref();
        if !self.version.host_can_send(action) {
            return Err("invalid host-originated action".into());
        }
        self.version.validate(action, &payload, false)?;
        self.config.track_status(action, &payload);
        Ok(self.enqueue(action, payload, Origin::Host))
    }
    /// Exactly one station CALL may be waiting for its response at a time.
    fn ready(&self) -> bool {
        self.link.waiting.is_none()
            && self.link.queue.front().is_some_and(|call| {
                self.link.registration == Registration::Accepted
                    || matches!(call.origin, Origin::Boot)
                    // A controlled reset acknowledges the request and can
                    // report its final meter before the controller reboots.
                    || (matches!(self.supply, Supply::Resetting { .. })
                        && matches!(call.origin, Origin::End(_))
                        && matches!(&call.frame, Frame::Call { payload, .. }
                            if payload["reason"] == "SoftReset" || payload["transactionInfo"]["stoppedReason"] == "ImmediateReset"))
            })
    }
    /// Results can pass an outstanding station CALL.
    pub fn take_outbound(&mut self) -> Vec<Frame> {
        if !self.online() || self.supply == Supply::Off {
            return vec![];
        }
        let mut frames = std::mem::take(&mut self.link.replies);
        if self.ready() {
            let mut call = self.link.queue.pop_front().unwrap();
            call.sent = true;
            frames.push(call.frame.clone());
            self.link.waiting = Some(call);
        }
        frames
    }
    pub fn in_flight(&self) -> Option<&Frame> {
        self.link.waiting.as_ref().map(|c| &c.frame)
    }
    pub fn pending_commands(&self) -> impl Iterator<Item = u64> + '_ {
        self.commands.in_flight()
    }
    pub fn receive(&mut self, raw: &str) -> Result<(), String> {
        self.receive_frame(Frame::parse(raw)?)
    }
    pub fn receive_frame(&mut self, frame: Frame) -> Result<(), String> {
        if !self.online()
            || self.supply == Supply::Off
            || (!self.powered() && matches!(frame, Frame::Call { .. }))
        {
            return Err("station offline".into());
        }
        if frame.id().is_empty() || frame.id().chars().count() > 36 {
            return Err("invalid message id".into());
        }
        if let Frame::Call {
            id,
            action,
            payload,
        } = frame
        {
            return self.request(&id, &action, payload);
        }
        let Some(Call {
            frame: Frame::Call { id, action, .. },
            ..
        }) = &self.link.waiting
        else {
            return Err("unsolicited response".into());
        };
        if id != frame.id() {
            return Err("mismatched message id".into());
        }
        let result = if let Frame::Result { payload, .. } = &frame {
            self.version.validate(action, payload, true)?;
            Some(payload)
        } else {
            None
        };
        let call = self.link.waiting.take().unwrap();
        match call.origin {
            Origin::Boot => self.boot_result(result),
            Origin::Heartbeat => self.schedule_heartbeat(),
            Origin::Authorize(n) => self.authorized(n, result),
            Origin::Start(n) => self.started(n, result),
            Origin::End(n) => {
                self.transactions.remove(&n);
            }
            Origin::Host => self.link.host_results.push(frame),
            Origin::Notify | Origin::Update(_) => {}
        }
        Ok(())
    }

    fn request(&mut self, id: &str, action: &str, payload: Value) -> Result<(), String> {
        if let Some(answer) = self.link.answered.iter().find(|f| f.id() == id) {
            self.link.replies.push(answer.clone());
            return Ok(());
        }
        if self.link.inbound.contains_key(id) {
            return Ok(());
        }
        self.link.inbound.insert(id.into(), action.into());
        match self.version.direction(action) {
            None => self.error(id, "NotImplemented", "Unknown action"),
            Some(Direction::Station) => self.error(id, "NotSupported", "Wrong direction"),
            _ if self.retired => self.error(id, "GenericError", "Retired charger"),
            _ if self.version.validate(action, &payload, false).is_err() => {
                let code = if self.version == Version::V16 {
                    "FormationViolation"
                } else {
                    "FormatViolation"
                };
                self.error(id, code, "Invalid request payload");
            }
            // Optional negative selectors cannot become an omitted selector
            // and accidentally authorize a cabinet-wide change.
            _ if [
                &payload,
                &payload["chargingProfileCriteria"],
                &payload["chargingProfile"],
            ]
            .iter()
            .any(|item| {
                ["connectorId", "evseId", "stackLevel"].iter().any(|key| {
                    item.get(*key)
                        .is_some_and(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()).is_none())
                })
            }) =>
            {
                self.error(
                    id,
                    "PropertyConstraintViolation",
                    "Invalid equipment scope or stack level",
                )
            }
            _ if self.link.registration != Registration::Accepted
                && !(self.link.registration == Registration::Pending
                    && matches!(
                        action,
                        "GetConfiguration"
                            | "ChangeConfiguration"
                            | "GetVariables"
                            | "SetVariables"
                            | "TriggerMessage"
                            | "GetBaseReport"
                    )) =>
            {
                self.error(id, "SecurityError", "Registration required");
            }
            _ => self.handle(id, action, &payload),
        }
        Ok(())
    }

    pub(super) fn incoming_action(&self, id: &str) -> &str {
        self.link
            .inbound
            .get(id)
            .map(String::as_str)
            .unwrap_or_default()
    }
    pub(super) fn reply_status(&mut self, id: &str, status: &str) {
        self.reply(id, json!({"status":status}));
    }
    pub(super) fn reply(&mut self, id: &str, payload: Value) {
        self.respond(Frame::Result {
            id: id.into(),
            payload,
        });
    }
    fn error(&mut self, id: &str, code: &str, description: &str) {
        self.respond(Frame::Error {
            id: id.into(),
            code: code.into(),
            description: description.into(),
            details: json!({}),
        });
    }
    fn respond(&mut self, frame: Frame) {
        if self.link.inbound.remove(frame.id()).is_none() {
            return;
        }
        if self.link.answered.len() >= 128 {
            self.link.answered.pop_front();
        }
        self.link.answered.push_back(frame.clone());
        self.link.replies.push(frame);
    }
    pub(super) fn delegate(&mut self, id: &str, action: &str, payload: &Value) {
        self.link.pending_host.insert(id.into(), action.into());
        self.link.host_requests.push(Frame::Call {
            id: id.into(),
            action: action.into(),
            payload: payload.clone(),
        });
    }
    pub fn take_host_requests(&mut self) -> Vec<Frame> {
        std::mem::take(&mut self.link.host_requests)
    }
    pub fn take_host_results(&mut self) -> Vec<Frame> {
        std::mem::take(&mut self.link.host_results)
    }
    pub fn pending_host_requests(&self) -> &BTreeMap<String, String> {
        &self.link.pending_host
    }
    pub fn host_reply(&mut self, id: &str, payload: Value) -> Result<(), String> {
        let action = self
            .link
            .pending_host
            .get(id)
            .ok_or("unknown device request")?;
        self.version.validate(action, &payload, true)?;
        self.link.pending_host.remove(id);
        self.reply(id, payload);
        Ok(())
    }
    pub fn host_unavailable(&mut self, id: &str) -> Result<(), String> {
        self.link
            .pending_host
            .remove(id)
            .ok_or("unknown device request")?;
        self.error(id, "NotSupported", "Device facility unavailable");
        Ok(())
    }
    pub(super) fn submit(&mut self, op: Operation, effect: Effect) {
        self.commands.submit(op, effect);
    }
}

impl kwt_server::adapter::CommandReview for Station {
    fn queued_commands(&self) -> impl Iterator<Item = (u64, &Operation)> {
        self.commands.queued()
    }
    fn take_command(&mut self, id: u64) -> Option<CommandRequest> {
        self.commands.take_one(&self.clock.network_id, id)
    }
}

impl CommandSource for Station {
    fn take_commands(&mut self) -> Vec<CommandRequest> {
        self.commands.take(&self.clock.network_id)
    }
    fn command_result(&mut self, id: u64, result: CommandOutcome) -> Result<(), String> {
        let ok = result.status != CommandStatus::Rejected;
        let ack = if ok { "Accepted" } else { "Rejected" };
        match self.commands.complete(id)? {
            Effect::Revoked => {}
            Effect::Admission { attempt, allow } => {
                if !ok
                    && allow
                    && self
                        .plug
                        .as_ref()
                        .is_some_and(|p| p.attempt == attempt && p.awaiting)
                {
                    self.finish(attempt.number, "DeAuthorized");
                }
            }
            Effect::Control { id } => {
                let status = if ok
                    && result.status == CommandStatus::Pending
                    && (self.incoming_action(&id) == "ChangeAvailability"
                        || self.version == Version::V201 && self.incoming_action(&id) == "Reset")
                {
                    "Scheduled"
                } else {
                    ack
                };
                self.reply_status(&id, status);
            }
            Effect::Stop { id, attempt } => {
                if ok && let Some(tx) = self.transactions.get_mut(&attempt.number) {
                    tx.remote_stop = true;
                }
                self.reply_status(&id, ack);
            }
            Effect::Unlock { id, attempt } => {
                if ok {
                    if self.plug.as_ref().is_some_and(|p| p.attempt == attempt) {
                        self.unlocks.insert(id, attempt);
                    } else {
                        self.reply_status(&id, "Unlocked");
                    }
                } else {
                    self.reply_status(&id, "UnlockFailed");
                }
            }
            Effect::Profile { kw, change } => {
                if ok {
                    self.applied = kw;
                }
                if let Some((id, next)) = change {
                    if ok {
                        self.profiles = next;
                    }
                    let status = if !ok && self.incoming_action(&id) == "ClearChargingProfile" {
                        "Unknown"
                    } else {
                        ack
                    };
                    self.reply_status(&id, status);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kwt_server::{Config, Layout};

    fn station() -> Station {
        let mut network = Network::new(vec![Config::accelerated(1, Layout::Express)]).unwrap();
        network.step();
        let charger = network.equipment().next().unwrap().id;
        let epoch = "2026-01-01T00:00:00Z".parse().unwrap();
        Station::new(&network, charger, Version::V201, epoch).unwrap()
    }

    /// The reason is set exactly when the station is unreachable.
    fn reason(s: &Station) -> Option<OfflineReason> {
        assert_eq!(s.offline_reason().is_none(), s.reachable());
        s.offline_reason()
    }

    #[test]
    fn a_live_station_needs_only_its_link() {
        let mut s = station();
        // A closed socket is the host's to open again.
        assert_eq!(reason(&s), None);
        s.link.online = true;
        assert_eq!(reason(&s), None);
        s.link.lost = true;
        assert_eq!(reason(&s), Some(OfflineReason::LinkLost));
        s.link.online = false;
        assert_eq!(reason(&s), Some(OfflineReason::LinkLost));
    }

    #[test]
    fn power_off_comes_before_a_lost_link() {
        let mut s = station();
        s.link.online = true;
        s.supply = Supply::Off;
        assert_eq!(reason(&s), Some(OfflineReason::PowerOff));
        s.link.lost = true;
        assert_eq!(reason(&s), Some(OfflineReason::PowerOff));
    }

    #[test]
    fn a_reset_keeps_its_connection_until_the_reply_leaves() {
        let mut s = station();
        s.link.online = true;
        s.supply = Supply::Resetting {
            until: s.clock.tick + 10,
        };
        s.link.inbound.insert("r".into(), "Reset".into());
        assert_eq!(reason(&s), None);
        s.link.inbound.clear();
        assert_eq!(reason(&s), Some(OfflineReason::Restarting));
        s.link.lost = true;
        assert_eq!(reason(&s), Some(OfflineReason::Restarting));
    }

    #[test]
    fn a_retired_station_closes_after_its_last_message() {
        let mut s = station();
        s.retired = true;
        s.link.online = true;
        s.link.replies.push(Frame::Result {
            id: "1".into(),
            payload: json!({}),
        });
        assert_eq!(reason(&s), None);
        s.link.replies.clear();
        assert_eq!(reason(&s), Some(OfflineReason::Retired));
        s.supply = Supply::Off;
        s.link.lost = true;
        assert_eq!(reason(&s), Some(OfflineReason::Retired));
    }

    #[test]
    fn reasons_use_snake_case() {
        let names = [
            OfflineReason::Retired,
            OfflineReason::PowerOff,
            OfflineReason::Restarting,
            OfflineReason::LinkLost,
        ]
        .map(|r| serde_json::to_value(r).unwrap());
        assert_eq!(
            names,
            [
                json!("retired"),
                json!("power_off"),
                json!("restarting"),
                json!("link_lost")
            ]
        );
    }
}
