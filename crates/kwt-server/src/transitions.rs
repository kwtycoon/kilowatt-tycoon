//! Observe the engine at its transition points, independently of the
//! presentation cadence. Walk pads in installation order, not ECS order.
use super::*;
use kwt_engine::{control::OutletControl, rf::LinkState};

pub(super) fn install(app: &mut App) {
    app.init_resource::<PendingEvents>().add_systems(
        Update,
        starts
            .after(GameSystemSet::Arrival)
            .before(GameSystemSet::ChargerUpdate),
    );
}

// A very short charge can both start and settle in this update. Record the
// opening before dispatch/delivery, including when the first offer is zero.
fn starts(
    mut obs: ResMut<Observations>,
    mut pending: ResMut<PendingEvents>,
    index: Res<ChargerIndex>,
    units: Query<&Charger>,
) {
    for o in &mut obs.outlets {
        if o.charging || o.contact.is_none() {
            continue;
        }
        let (x, y) = o.pad;
        if let Some(e) = index.get_by_position(o.charger_id.location, x, y)
            && units.get(e).is_ok_and(|c| c.is_charging)
        {
            o.start(&mut pending.0);
        }
    }
}

/// One charger as its protocols see it. These rules turn its state into
/// [`Transition`]s for any host, whatever world its drivers live in.
impl Outlet {
    /// `serial` and `wh` continue the session numbers and energy register of
    /// a charger that was in use before. A new one starts at zero.
    pub fn new(
        charger_id: ChargerId,
        pad: (i32, i32),
        rating: f32,
        leads: kwt_engine::charger::LeadSet,
        serial: u64,
        wh: f64,
    ) -> Self {
        Self {
            charger_id,
            pad,
            rating,
            leads: (0..leads.count()).map(|i| leads.standard(i)).collect(),
            session_serial: serial,
            opening_wh: wh,
            wh,
            register: kwt_engine::control::Register { wh, ..default() },
            ..default()
        }
    }

    /// The next cable connection. Its energy counts from here.
    pub fn begin_attempt(&mut self, number: u64) {
        if self.attempt != number {
            self.opening_wh = self.wh;
            self.attempt = number;
        }
    }

    /// Advance the register by what this driver received since `before`.
    pub fn deliver(&mut self, before: f32, kwh: f32) {
        if self.metered_attempt != Some(self.attempt) {
            self.register.open(before);
            self.metered_attempt = Some(self.attempt);
        }
        self.register.read(kwh);
    }

    pub fn start(&mut self, events: &mut Vec<Transition>) {
        let Some(contact) = self.contact.as_mut() else {
            return;
        };
        if contact.session.is_some() {
            return;
        }
        self.session_serial += 1;
        let session = SessionId {
            charger: self.charger_id,
            serial: self.session_serial,
        };
        contact.session = Some(session);
        self.charging = true;
        self.awaiting_admission = false;
        events.push(Transition::ChargingStarted {
            session,
            attempt: contact.attempt,
            visit: contact.visit.clone(),
            opening_wh: self.wh,
            soc_percent: self.soc_percent,
        });
    }

    pub fn connect(
        &mut self,
        visit: &str,
        vehicle_id: Option<&str>,
        lead: usize,
        supervised: bool,
        connected_tick: u64,
        events: &mut Vec<Transition>,
    ) {
        let attempt = AttemptId {
            connector: self.connector_id(lead).expect("installed lead"),
            number: self.attempt,
        };
        self.contact = Some(Contact {
            connected_tick,
            attempt,
            visit: visit.into(),
            session: None,
        });
        self.awaiting_admission = supervised;
        events.push(Transition::VehicleConnected {
            vehicle_id: vehicle_id.map(str::to_owned),
            attempt,
            visit: visit.into(),
        });
        if self.reservation.as_ref().is_some_and(|r| r.visit == visit) {
            self.end_reservation(ReservationEnd::Used, events);
        }
        if supervised {
            events.push(Transition::AuthorizationRequested {
                attempt,
                visit: visit.into(),
            });
        }
    }

    pub fn end_reservation(&mut self, reason: ReservationEnd, events: &mut Vec<Transition>) {
        if let Some(r) = self.reservation.take() {
            events.push(Transition::ReservationEnded {
                charger: self.charger_id,
                id: r.id,
                reason,
            });
        }
    }

    /// Applied controls are visible between steps. kW and Wh change only
    /// in the physical delivery system.
    pub fn hardware<O>(
        &mut self,
        c: &Charger<O>,
        limit_until: Option<u64>,
        control: &OutletControl,
        events: &mut Vec<Transition>,
    ) {
        let charger = self.charger_id;
        let offline = c.link == LinkState::Offline;
        if self.offline != offline {
            self.offline = offline;
            events.push(Transition::ChargerLinkChanged {
                charger,
                online: !offline,
            });
        }
        if self.active_fault != c.current_fault {
            if let Some(fault) = self.active_fault {
                events.push(Transition::FaultCleared {
                    charger,
                    fault,
                    reported: self.fault_reported,
                    automatic: c.automatic_fix,
                });
                self.fault_reported = false;
            }
            if let Some(fault) = c.current_fault {
                self.fault_revision = self.fault_revision.wrapping_add(1);
                events.push(Transition::FaultRaised { charger, fault });
            }
            self.active_fault = c.current_fault;
        }
        let hardware = c.hardware_reason();
        if self.hardware != hardware {
            self.hardware = hardware;
            events.push(Transition::HardwareChanged { charger, hardware });
        }
        if let Some(fault) = c.current_fault
            && c.fault_is_detected
            && !self.fault_reported
        {
            self.fault_reported = true;
            events.push(Transition::FaultDetected { charger, fault });
        }
        if (self.limit, self.limit_until) != (control.ceiling_kw, limit_until) {
            self.limit = control.ceiling_kw;
            self.limit_until = limit_until;
            events.push(Transition::LimitChanged {
                charger,
                kw: self.limit,
                until: self.limit_until,
            });
        }
        if self.withdrawing != control.withdraw {
            events.push(Transition::AvailabilityChanged {
                charger,
                enabled: !control.withdraw,
            });
        }
        // A post-charge fee may be settled when the cable disengages.
        // Refresh it without taking a second meter reading or creating a sale.
        self.revenue = c.total_revenue;
        self.disabled = c.is_disabled;
        self.isolated = c.isolated;
        if self.isolated {
            self.kw = 0.;
            self.requested_kw = 0.;
        }
        self.withdrawing = control.withdraw;
        self.jammed = c.connectors.jammed;
        self.finish = c.connectors.finish;
        let status = self.hardware_status(c);
        if self.status != status {
            self.status = status;
            events.push(Transition::ChargerStatusChanged { charger, status });
        }
    }

    /// What the protocols report. A restarting charger is unavailable. A
    /// failed payment terminal still accepts network-authorized sessions.
    /// Lost links have no status. The
    /// management system hears nothing.
    pub fn hardware_status<O>(&self, c: &Charger<O>) -> ChargerStatus {
        if c.isolated || c.is_restarting() {
            ChargerStatus::Unavailable
        } else if c.hardware_reason().is_some()
            || c.current_fault.is_some_and(|fault| fault.stops_charging())
        {
            ChargerStatus::Faulted
        } else if self.disabled {
            ChargerStatus::Unavailable
        } else if self.charging {
            if self.kw > 0. {
                ChargerStatus::Charging
            } else {
                ChargerStatus::Suspended
            }
        } else if self.contact.is_some() {
            ChargerStatus::Connected
        } else if self.reservation.is_some() {
            ChargerStatus::Reserved
        } else if self.withdrawing || c.reserved_for_service() {
            ChargerStatus::Unavailable
        } else {
            ChargerStatus::Available
        }
    }

    /// `since` is the tick at which this interval's energy began to flow. It
    /// may be omitted for an interval of one tick.
    pub fn read_meter<O>(
        &mut self,
        c: &Charger<O>,
        rate: Option<EnergyRate>,
        since: Option<u64>,
        events: &mut Vec<Transition>,
    ) {
        if c.is_charging && !self.charging {
            // A driver may also start via promotion after delivery.
            self.start(events);
        }
        let previous_wh = self.wh;
        self.wh = self.register.wh;
        self.kw = c.flow.output_kw;
        self.requested_kw = c.requested_power_kw;
        let receipt = c.receipt.as_ref().filter(|r| r.serial != self.receipts);
        self.sale = receipt.map(|r| r.revenue);
        self.receipts = c.receipt.as_ref().map_or(0, |r| r.serial);
        if self.charging
            && let Some(Contact {
                attempt,
                session: Some(session),
                ..
            }) = &self.contact
        {
            let session = *session;
            let reading = MeterReading {
                session,
                attempt: *attempt,
                power_kw: self.kw,
                rate,
                since,
                meter_wh: self.wh,
                energy_wh: self.wh - self.opening_wh,
                soc_percent: self.soc_percent,
            };
            if c.is_charging {
                match (self.status, self.kw > 0.) {
                    (ChargerStatus::Suspended, true) => {
                        events.push(Transition::ChargingResumed { session })
                    }
                    (s, false) if s != ChargerStatus::Suspended => {
                        events.push(Transition::ChargingSuspended { session })
                    }
                    _ => {}
                }
            }
            if self.wh != previous_wh {
                events.push(Transition::MeterUpdated(reading));
            }
            if !c.is_charging {
                events.push(Transition::ChargingStopped {
                    reading: MeterReading {
                        power_kw: 0.,
                        ..reading
                    },
                    interrupted: receipt.is_none_or(|r| r.interrupted),
                    remote: std::mem::take(&mut self.remote_stop),
                    revenue: self.sale,
                });
            }
        }
        self.charging = c.is_charging;
        self.engaged = c.connectors.engaged;
        if self.engaged.is_none() {
            self.disconnect(events);
        }
    }

    pub fn disconnect(&mut self, events: &mut Vec<Transition>) {
        if let Some(contact) = self.contact.take() {
            self.awaiting_admission = false;
            self.soc_percent = None;
            events.push(Transition::VehicleDisconnected(contact));
        }
    }
}
