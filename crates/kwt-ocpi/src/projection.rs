//! OCPI inventory and billing come from immutable physical identities
//! and the engine's settled meter. A CDR freezes the original site data.
use super::*;

impl From<ChargerStatus> for EvseStatus {
    fn from(status: ChargerStatus) -> Self {
        match status {
            ChargerStatus::Available => Self::Available,
            ChargerStatus::Reserved => Self::Reserved,
            ChargerStatus::Connected => Self::Blocked,
            ChargerStatus::Charging | ChargerStatus::Suspended => Self::Charging,
            ChargerStatus::Unavailable => Self::Inoperative,
            ChargerStatus::Faulted => Self::OutOfOrder,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Port {
    pub equipment: InstalledCharger,
    pub contact: Option<Contact>,
    pub awaiting: bool,
    pub status: ChargerStatus,
    pub offline: bool,
    pub powered: bool,
    pub grant: Option<Grant>,
    pub reservation: Option<Reservation>,
    pub vehicle: Option<String>,
    pub session_id: Option<String>,
    pub other_limits: Vec<PowerConstraint>,
    pub profile_limit: Option<PowerConstraint>,
    pub watch: Option<profiles::Watch>,
    pub driver_kw: Option<f32>,
    pub driver_kwh: Option<f32>,
    pub preference: Option<Goal>,
}

impl Port {
    /// Without a link or a supply, the charger can't hear its operator.
    pub fn reachable(&self) -> bool {
        self.powered && !self.offline
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub value: Session,
    // A single party can have both roles. Local customers never acquire
    // roaming visibility just by sharing the CPO's party identifier.
    pub roaming: bool,
    pub reservation: Option<u64>,
    pub charge: Option<Box<Charge>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Charge {
    pub key: SessionId,
    pub attempt: AttemptId,
    pub started: u64,
    pub last_push: u64,
    pub location: CdrLocation,
    pub meter: MeterReading,
    pub billing: billing::Billing,
}

impl Cpo {
    pub fn location(&self, id: LocationId) -> Option<&Location> {
        self.locations.get(&id.0)
    }
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions
            .get(&id.to_ascii_uppercase())
            .map(|s| &s.value)
    }
    pub fn meter(&self, id: &str) -> Option<MeterReading> {
        self.sessions
            .get(&id.to_ascii_uppercase())?
            .charge
            .as_ref()
            .map(|c| c.meter)
    }
    pub fn cdr(&self, id: &str) -> Option<&Cdr> {
        self.cdrs.get(&id.to_ascii_uppercase())
    }
    pub fn cdrs(&self) -> impl Iterator<Item = &Cdr> {
        self.cdrs.values()
    }
    /// Drop the sessions that ended, and their CDRs. For a host whose peers
    /// have received them all and never ask for a list.
    pub fn forget_settled(&mut self) {
        self.sessions
            .retain(|_, s| s.value.status != SessionStatus::Completed);
        self.cdrs.clear();
    }
    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.sessions.values().map(|r| &r.value)
    }

    pub(super) fn install(&mut self, equipment: InstalledCharger, status: ChargerStatus) {
        let id = equipment.id;
        let at = self.time();
        let uid = self.config.evse_uid(id);
        let tariff = self.rate_ids[&id.location.0].clone();
        let w = (equipment.rating_kw * 1000.).round() as i32;
        let v = i32::from(equipment.nominal_voltage());
        let connectors = equipment
            .connectors
            .iter()
            .map(|(lead, model)| Connector {
                id: lead.number.to_string(),
                standard: connector_type_for(*model),
                format: ConnectorFormat::Cable,
                power_type: power_type_for(equipment.charger_type()),
                max_voltage: v,
                max_amperage: (w + v - 1) / v,
                max_electric_power: w,
                tariff_ids: vec![tariff.clone()],
                last_updated: at.clone(),
            })
            .collect();
        let mut capabilities = vec![
            Capability::ChargingPreferencesCapable,
            Capability::ChargingProfileCapable,
            Capability::Reservable,
            Capability::UnlockCapable,
        ];
        if self.supervised.contains(&id.location.0) {
            capabilities.extend([Capability::RemoteStartStopCapable, Capability::RfidReader]);
        }
        let evse = Evse {
            evse_id: format!(
                "{}*{}*E{}",
                self.config.country_code,
                self.config.party_id,
                uid.replace('-', "*")
            ),
            uid: uid.clone(),
            status: status.into(),
            capabilities,
            connectors,
            last_updated: at.clone(),
        };
        let location = self.locations.get_mut(&id.location.0).unwrap();
        location.last_updated = at;
        location.evses.push(evse);
        self.ports.insert(
            uid,
            Port {
                equipment,
                status,
                offline: false,
                powered: true,
                awaiting: false,
                contact: None,
                grant: None,
                reservation: None,
                vehicle: None,
                session_id: None,
                other_limits: Vec::new(),
                profile_limit: None,
                watch: None,
                driver_kw: None,
                driver_kwh: None,
                preference: None,
            },
        );
    }

    pub(super) fn send_location(&mut self, site: u32) {
        let location = &self.locations[&site];
        let path = location.id.clone();
        self.push(Method::Put, module::LOCATIONS, &path, json!(location));
    }
    /// The operator can't know the state of a charger it can't hear. The last
    /// status is kept up to date here and published when the link returns.
    pub(super) fn set_link(&mut self, charger: ChargerId, online: bool) {
        let Some(port) = self.ports.get_mut(&self.config.evse_uid(charger)) else {
            return;
        };
        port.offline = !online;
        self.publish_status(charger);
    }
    fn publish_status(&mut self, charger: ChargerId) {
        if let Some(port) = self.ports.get(&self.config.evse_uid(charger)) {
            let status = if port.offline {
                EvseStatus::Unknown
            } else {
                port.status.into()
            };
            self.update_status(charger, status);
        }
    }
    fn update_status(&mut self, charger: ChargerId, status: EvseStatus) {
        let uid = self.config.evse_uid(charger);
        let at = self.time();
        let location = self.locations.get_mut(&charger.location.0).unwrap();
        let Some(evse) = location.evses.iter_mut().find(|e| e.uid == uid) else {
            return;
        };
        if evse.status == status {
            return;
        }
        evse.status = status;
        evse.last_updated = at.clone();
        location.last_updated = at.clone();
        let path = format!("{}/{}", location.id, uid);
        self.push(
            Method::Patch,
            module::LOCATIONS,
            &path,
            json!({"status":status,"last_updated":at}),
        );
    }
    pub(super) fn price(&mut self, site: LocationId, mode: kwt_server::PricingMode, price: f32) {
        let rate = EnergyRate {
            mode: Some(mode),
            price_per_kwh: price,
        };
        let id = self.config.tariff_id(site, rate);
        if self.rate_ids.get(&site.0) == Some(&id) {
            return;
        }
        let at = self.time();
        let tariff = self.config.tariff(site, rate, at.clone());
        self.push(Method::Put, module::TARIFFS, &id, json!(tariff));
        self.tariffs.insert(id.clone(), tariff);
        if let Some(old) = self.rate_ids.insert(site.0, id.clone())
            && old != id
        {
            let location = self.locations.get_mut(&site.0).unwrap();
            location.last_updated = at.clone();
            for evse in &mut location.evses {
                if evse.status == EvseStatus::Removed {
                    continue;
                }
                evse.last_updated = at.clone();
                for head in &mut evse.connectors {
                    head.tariff_ids = vec![id.clone()];
                    head.last_updated = at.clone();
                }
            }
            self.send_location(site.0);
            self.tariffs.shift_remove(&old);
            self.push(Method::Delete, module::TARIFFS, &old, Value::Null);
        }
    }
    fn open_session(
        &mut self,
        session: SessionId,
        attempt: AttemptId,
        opening: f64,
        soc_percent: Option<u8>,
    ) {
        let uid = self.config.evse_uid(session.charger);
        let hold = self.bookings.remove(&uid);
        let reservation = hold.as_ref().map(|b| b.serial);
        let id = reservation.map_or_else(
            || self.config.session_id(session),
            |n| self.config.reservation_id(n),
        );
        let port = self.ports.get_mut(&uid).unwrap();
        let reserved = hold.as_ref().map(|b| {
            let connected = port
                .contact
                .as_ref()
                .map_or(self.clock.tick, |c| c.connected_tick);
            (b.started, connected)
        });
        if let Some(contact) = port.contact.as_mut() {
            contact.session = Some(session);
        }
        port.awaiting = false;
        port.session_id = Some(id.clone());
        let roaming = port.grant.is_some() || hold.is_some();
        let mut grant = port
            .grant
            .take()
            .or_else(|| hold.as_ref().map(|b| b.grant.clone()))
            .unwrap_or_else(|| {
                // Local game visits do not borrow a partner's token identity.
                let uid = port
                    .vehicle
                    .as_ref()
                    .filter(|v| v.is_ascii() && v.len() <= 36)
                    .cloned()
                    .unwrap_or_else(|| id.clone());
                Grant {
                    method: AuthMethod::Whitelist,
                    reference: None,
                    token: CdrToken {
                        country_code: self.config.country_code.clone(),
                        party_id: self.config.party_id.clone(),
                        uid: uid.clone(),
                        token_type: TokenType::Other,
                        contract_id: uid,
                    },
                }
            });
        if grant.reference.is_none() {
            grant.reference = hold.and_then(|b| b.grant.reference);
        }
        let loc = &self.locations[&session.charger.location.0];
        let evse = loc.evses.iter().find(|e| e.uid == uid).unwrap();
        let connector = &evse.connectors[usize::from(attempt.connector.number) - 1];
        let frozen = CdrLocation {
            id: loc.id.clone(),
            name: Some(loc.name.clone()),
            address: loc.address.clone(),
            city: loc.city.clone(),
            postal_code: Some(loc.postal_code.clone()),
            country: loc.country.clone(),
            coordinates: loc.coordinates.clone(),
            evse_uid: uid.clone(),
            evse_id: evse.evse_id.clone(),
            connector_id: connector.id.clone(),
            connector_standard: connector.standard,
            connector_format: connector.format,
            connector_power_type: connector.power_type,
        };
        let now = self.time();
        let value = Session {
            country_code: loc.country_code.clone(),
            party_id: loc.party_id.clone(),
            id: id.clone(),
            start_date_time: now.clone(),
            end_date_time: None,
            kwh: 0.,
            cdr_token: grant.token,
            auth_method: grant.method,
            authorization_reference: grant.reference,
            location_id: loc.id.clone(),
            evse_uid: uid,
            connector_id: frozen.connector_id.clone(),
            currency: self.config.currency.clone(),
            charging_periods: vec![billing::period(
                now.clone(),
                connector.tariff_ids.first().cloned(),
                soc_percent,
            )],
            total_cost: None,
            status: SessionStatus::Active,
            last_updated: now,
        };
        self.sessions.insert(
            id.clone(),
            Record {
                value,
                roaming,
                reservation,
                charge: Some(Box::new(Charge {
                    key: session,
                    attempt,
                    started: self.clock.tick,
                    billing: billing::Billing::new(self.clock.tick, reserved),
                    last_push: self.clock.tick,
                    location: frozen,
                    meter: MeterReading {
                        session,
                        attempt,
                        meter_wh: opening,
                        rate: None,
                        since: None,
                        power_kw: 0.,
                        energy_wh: 0.,
                        soc_percent,
                    },
                })),
            },
        );
        self.push(
            Method::Put,
            module::SESSIONS,
            &id,
            json!(self.sessions[&id].value),
        );
    }

    fn read(&mut self, meter: MeterReading, close: Option<Option<f32>>) {
        let uid = self.config.evse_uid(meter.session.charger);
        let Some(port) = self.ports.get(&uid) else {
            return;
        };
        let reachable = port.reachable();
        let Some(id) = port.session_id.clone() else {
            return;
        };
        let now = self.time();
        let Some(record) = self
            .sessions
            .get_mut(&id)
            .filter(|s| s.value.status == SessionStatus::Active)
        else {
            return;
        };
        let Some(charge) = record.charge.as_mut().filter(|c| c.key == meter.session) else {
            return;
        };
        charge.billing.record(
            &self.config,
            &self.clock,
            &mut record.value,
            meter,
            charge.meter.energy_wh,
        );
        charge.meter = meter;
        let session = &mut record.value;
        session.kwh = meter.energy_wh / 1000.;
        session.last_updated = now.clone();
        if let Some(sale) = close {
            let cost = Price {
                before_taxes: kwt_server::posted_amount(sale.unwrap_or_default()),
                taxes: None,
            };
            session.status = SessionStatus::Completed;
            session.end_date_time = Some(now.clone());
            session.total_cost = Some(cost.clone());
            let tariffs = charge.billing.close(
                &self.config,
                meter.session.charger.location,
                session,
                sale.is_some(),
            );
            let cdr = Cdr {
                tariffs,
                country_code: session.country_code.clone(),
                party_id: session.party_id.clone(),
                id: id.clone(),
                start_date_time: charge.billing.start_time(&self.clock),
                end_date_time: now.clone(),
                session_id: Some(id.clone()),
                cdr_token: session.cdr_token.clone(),
                auth_method: session.auth_method,
                authorization_reference: session.authorization_reference.clone(),
                cdr_location: charge.location.clone(),
                currency: session.currency.clone(),
                charging_periods: charge.billing.cdr_periods(session, &self.clock),
                total_cost: cost.clone(),
                total_energy: session.kwh,
                total_energy_cost: Some(cost),
                total_time: charge.billing.duration(self.clock.tick),
                total_time_cost: None,
                last_updated: now,
            };
            let body = json!(session);
            self.push(Method::Put, module::SESSIONS, &id, body);
            self.push(Method::Post, module::CDRS, &id, json!(cdr));
            self.cdrs.insert(id.clone(), cdr);
            self.retire_profile(&id);
            let port = self.ports.get_mut(&uid).unwrap();
            port.preference = None;
            port.watch = None;
            port.session_id = None;
        } else if self.config.push
            && reachable
            && self.clock.tick - charge.last_push >= self.config.push_every_seconds * HZ
        {
            charge.last_push = self.clock.tick;
            // A replacement avoids appending the same cumulative period
            // again on every PATCH.
            let body = json!(session);
            self.push(Method::Put, module::SESSIONS, &id, body);
        }
    }

    pub(super) fn observe_event(&mut self, event: &Transition) {
        use Transition::*;
        let Some(charger) = event.charger() else {
            return;
        };
        let uid = self.config.evse_uid(charger);
        match event {
            ChargerInstalled(equipment) => {
                self.install(equipment.clone(), ChargerStatus::Available);
                self.send_location(charger.location.0);
            }
            ChargerRemoved { .. } => {
                self.update_status(charger, EvseStatus::Removed);
                self.ports.remove(&uid);
            }
            ChargerStatusChanged { status, .. } => {
                if let Some(port) = self.ports.get_mut(&uid) {
                    port.status = *status;
                }
                self.publish_status(charger);
            }
            ChargerLinkChanged { online, .. } => self.set_link(charger, *online),
            // The controller keeps its power while only its EVSE restarts.
            ChargerPowerChanged { reset, .. }
                if reset.is_some_and(kwt_server::ResetMode::evse_only) => {}
            ChargerPowerChanged { powered, .. } => {
                if let Some(port) = self.ports.get_mut(&uid) {
                    port.powered = *powered;
                }
            }
            VehicleConnected {
                attempt,
                visit,
                vehicle_id,
            } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.contact = Some(Contact {
                        connected_tick: self.clock.tick,
                        attempt: *attempt,
                        visit: visit.clone(),
                        session: None,
                    });
                    p.vehicle = vehicle_id.clone();
                    p.grant = None;
                }
            }
            VehicleDisconnected(_) => {
                self.close_unused(&uid);
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.contact = None;
                    p.awaiting = false;
                    p.vehicle = None;
                    p.grant = None;
                }
            }
            AuthorizationRequested { attempt, visit } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.awaiting = true;
                }
                self.start_on_connection(*attempt, visit);
            }
            AuthorizationDecided { .. } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.awaiting = false;
                }
            }
            ChargingStarted {
                session,
                attempt,
                opening_wh,
                soc_percent,
                ..
            } => self.open_session(*session, *attempt, *opening_wh, *soc_percent),
            ChargingSuspended { .. } => {
                if let Some(id) = self.ports[&uid].session_id.as_ref()
                    && let Some(charge) = self.sessions.get_mut(id).and_then(|s| s.charge.as_mut())
                {
                    charge.meter.power_kw = 0.;
                }
            }
            MeterUpdated(meter) => self.read(*meter, None),
            ChargingStopped {
                reading, revenue, ..
            } => self.read(*reading, Some(*revenue)),
            ReservationCreated { reservation, .. } => {
                self.observe_booking(&uid, reservation);
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.reservation = Some(reservation.clone());
                }
            }
            ReservationEnded { id, reason, .. } => {
                if *reason != kwt_server::ReservationEnd::Used
                    && self.bookings.get(&uid).is_some_and(|b| b.hold.id == *id)
                {
                    if *reason == kwt_server::ReservationEnd::Cancelled {
                        self.reservation_cancelled(&uid);
                    }
                    self.close_unused(&uid);
                }
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.reservation = None;
                }
            }
            _ => {}
        }
        self.physical_result(event);
    }
}
