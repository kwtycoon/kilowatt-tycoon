//! OCPI inventory and billing come from immutable physical identities
//! and the engine's settled meter. A CDR freezes the original site data.
use super::*;

fn digits(mut n: u64) -> String {
    let mut value = Vec::new();
    loop {
        value.push(
            char::from_digit((n % 36) as u32, 36)
                .unwrap()
                .to_ascii_uppercase(),
        );
        n /= 36;
        if n == 0 {
            break;
        }
    }
    value.into_iter().rev().collect()
}

pub fn evse_uid(charger: ChargerId) -> String {
    format!(
        "{}-{}",
        digits(u64::from(charger.location.0)),
        digits(charger.serial)
    )
}
pub fn session_id(session: SessionId) -> String {
    // 7 + 1 + 13 + 1 + 13 characters at maximum.
    format!("{}-{}", evse_uid(session.charger), digits(session.serial))
}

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
    pub grant: Option<Grant>,
    pub reservation: Option<Reservation>,
    pub vehicle: Option<String>,
    pub other_kw: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Record {
    pub key: SessionId,
    pub attempt: AttemptId,
    pub started: u64,
    pub last_push: u64,
    pub value: Session,
    pub location: CdrLocation,
    pub meter: MeterReading,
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
        self.sessions.get(&id.to_ascii_uppercase()).map(|s| s.meter)
    }
    pub fn cdr(&self, id: &str) -> Option<&Cdr> {
        self.cdrs.get(&id.to_ascii_uppercase())
    }
    pub fn cdrs(&self) -> impl Iterator<Item = &Cdr> {
        self.cdrs.values()
    }
    pub fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.sessions.values().map(|r| &r.value)
    }

    pub(super) fn install(&mut self, equipment: InstalledCharger, status: ChargerStatus) {
        let id = equipment.id;
        let at = self.time();
        let uid = evse_uid(id);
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
        let evse = Evse {
            evse_id: format!(
                "{}*{}*E{}",
                self.config.country_code,
                self.config.party_id,
                uid.replace('-', "*")
            ),
            uid: uid.clone(),
            status: status.into(),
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
                awaiting: false,
                contact: None,
                grant: None,
                reservation: None,
                vehicle: None,
                other_kw: None,
            },
        );
    }

    pub(super) fn send_location(&mut self, site: u32) {
        let location = &self.locations[&site];
        let path = location.id.clone();
        self.push(Method::Put, "locations", &path, json!(location));
    }
    fn update_status(&mut self, charger: ChargerId, status: EvseStatus) {
        let uid = evse_uid(charger);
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
            "locations",
            &path,
            json!({"status":status,"last_updated":at}),
        );
    }
    pub(super) fn price(&mut self, site: LocationId, mode: kwt_server::PricingMode, price: f32) {
        let id = tariff_id(site, mode);
        let price = (f64::from(price) * 1e6).round() / 1e6;
        if self
            .tariffs
            .get(&id)
            .is_some_and(|old| old.elements[0].price_components[0].price == price)
        {
            return;
        }
        let at = self.time();
        let tariff = Tariff {
            country_code: self.config.country_code.clone(),
            party_id: self.config.party_id.clone(),
            id: id.clone(),
            currency: self.config.currency.clone(),
            elements: vec![TariffElement {
                price_components: vec![PriceComponent {
                    component_type: TariffDimensionType::Energy,
                    price,
                    step_size: 1,
                }],
                restrictions: None,
            }],
            tax_included: TaxIncluded::No,
            tariff_alt_text: None,
            last_updated: at.clone(),
        };
        self.push(Method::Put, "tariffs", &id, json!(tariff));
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
            self.tariffs.remove(&old);
            self.push(Method::Delete, "tariffs", &old, Value::Null);
        }
    }
    fn open_session(&mut self, session: SessionId, attempt: AttemptId, opening: f64) {
        let uid = evse_uid(session.charger);
        let id = session_id(session);
        let port = self.ports.get_mut(&uid).unwrap();
        if let Some(contact) = port.contact.as_mut() {
            contact.session = Some(session);
        }
        port.awaiting = false;
        let grant = port.grant.take().unwrap_or_else(|| {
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
            charging_periods: vec![ChargingPeriod {
                start_date_time: now.clone(),
                dimensions: vec![
                    CdrDimension {
                        dimension_type: CdrDimensionType::Energy,
                        volume: 0.,
                    },
                    CdrDimension {
                        dimension_type: CdrDimensionType::Power,
                        volume: 0.,
                    },
                ],
                tariff_id: connector.tariff_ids.first().cloned(),
            }],
            total_cost: None,
            status: SessionStatus::Active,
            last_updated: now,
        };
        self.push(Method::Put, "sessions", &id, json!(value));
        self.sessions.insert(
            id,
            Record {
                key: session,
                attempt,
                started: self.clock.tick,
                last_push: self.clock.tick,
                value,
                location: frozen,
                meter: MeterReading {
                    session,
                    attempt,
                    meter_wh: opening,
                    power_kw: 0.,
                    energy_wh: 0.,
                },
            },
        );
    }

    fn read(&mut self, meter: MeterReading, close: Option<Option<f32>>) {
        let id = session_id(meter.session);
        let now = self.time();
        let Some(record) = self
            .sessions
            .get_mut(&id)
            .filter(|s| s.value.status == SessionStatus::Active)
        else {
            return;
        };
        record.meter = meter;
        let session = &mut record.value;
        let duration = (self.clock.tick - record.started) as f64 / (HZ as f64 * 3600.);
        session.kwh = meter.energy_wh / 1000.;
        session.last_updated = now.clone();
        let dimensions = &mut session.charging_periods[0].dimensions;
        dimensions[0].volume = session.kwh;
        // POWER in an OCPI charging period is an average. The instant
        // cabinet reading is separately available via meter(session_id).
        dimensions[1].volume = if duration > 0. {
            session.kwh / duration
        } else {
            0.
        };
        if let Some(sale) = close {
            let cost = Price {
                before_taxes: (f64::from(sale.unwrap_or_default()) * 100.).round() / 100.,
                taxes: None,
            };
            session.status = SessionStatus::Completed;
            session.end_date_time = Some(now.clone());
            session.total_cost = Some(cost.clone());
            let cdr = Cdr {
                country_code: session.country_code.clone(),
                party_id: session.party_id.clone(),
                id: id.clone(),
                start_date_time: session.start_date_time.clone(),
                end_date_time: now.clone(),
                session_id: Some(id.clone()),
                cdr_token: session.cdr_token.clone(),
                auth_method: session.auth_method,
                authorization_reference: session.authorization_reference.clone(),
                cdr_location: record.location.clone(),
                currency: session.currency.clone(),
                charging_periods: session.charging_periods.clone(),
                total_cost: cost,
                total_energy: session.kwh,
                total_energy_cost: None,
                total_time: duration,
                total_time_cost: None,
                last_updated: now,
            };
            let body = json!(session);
            self.push(Method::Put, "sessions", &id, body);
            self.push(Method::Post, "cdrs", "", json!(cdr));
            self.cdrs.insert(id.clone(), cdr);
            self.retire_profile(&id);
        } else if self.config.push
            && self.clock.tick - record.last_push >= self.config.push_every_seconds * HZ
        {
            record.last_push = self.clock.tick;
            // A replacement avoids appending the same cumulative period
            // again on every PATCH.
            let body = json!(session);
            self.push(Method::Put, "sessions", &id, body);
        }
    }

    pub(super) fn observe_event(&mut self, event: &Transition) {
        use Transition::*;
        let Some(charger) = event.charger() else {
            return;
        };
        let uid = evse_uid(charger);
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
                self.update_status(charger, (*status).into());
            }
            VehicleConnected {
                attempt,
                visit,
                vehicle_id,
            } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.contact = Some(Contact {
                        attempt: *attempt,
                        visit: visit.clone(),
                        session: None,
                    });
                    p.vehicle = vehicle_id.clone();
                    p.grant = None;
                }
            }
            VehicleDisconnected(_) => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.contact = None;
                    p.awaiting = false;
                    p.vehicle = None;
                    p.grant = None;
                }
            }
            AuthorizationRequested { .. } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.awaiting = true;
                }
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
                ..
            } => self.open_session(*session, *attempt, *opening_wh),
            ChargingSuspended { session } => {
                if let Some(s) = self.sessions.get_mut(&session_id(*session)) {
                    s.meter.power_kw = 0.;
                }
            }
            MeterUpdated(meter) => self.read(*meter, None),
            ChargingStopped {
                reading, revenue, ..
            } => self.read(*reading, Some(*revenue)),
            ReservationCreated { reservation, .. } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.reservation = Some(reservation.clone());
                }
            }
            ReservationEnded { .. } => {
                if let Some(p) = self.ports.get_mut(&uid) {
                    p.reservation = None;
                }
            }
            _ => {}
        }
        self.physical_result(event);
    }
}
