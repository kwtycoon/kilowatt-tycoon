//! Apply equipment operations to the live station, using the same engine
//! checks and handoff mechanics as the game.
use super::*;
use kwt_engine::{control::OutletControl, faults::RemoteResult, headless::FaultRolls};

impl Network {
    /// Commit hardware changes from game rules that run at this same tick,
    /// e.g. an on-site repair. Never runs delivery or advances the clock.
    pub fn refresh_charger(&mut self, charger: ChargerId) -> Result<(), &'static str> {
        let station = self
            .sites
            .get_mut(&charger.location.0)
            .ok_or("unknown site")?;
        let index = station.outlet_index(charger)?;
        let entity = station.entity(index)?;
        station.sync_outlet(index, entity);
        self.journal.collect(station);
        Ok(())
    }
}

impl Station {
    /// Cabinet history for presentation includes the open sale. Leave the
    /// live units' settled totals alone so closing readings remain exact.
    pub fn cabinet_readings(&self) -> Vec<Charger> {
        let world = self.world();
        let mut carry = std::collections::BTreeMap::new();
        if self.engine.periods.has_carried_energy()
            && let Some(mut drivers) = world.try_query::<&Driver>()
        {
            for driver in drivers.iter(world) {
                let prior = self.engine.periods.prior_delivery_kwh(&driver.evcc_id);
                if prior > 0. {
                    carry.insert(driver.id.as_str(), prior);
                }
            }
        }
        self.observations()
            .outlets
            .iter()
            .enumerate()
            .filter_map(|(i, outlet)| {
                let mut unit = world.get::<Charger>(self.entity(i).ok()?)?.clone();
                // Only the simulation needs the next draw and the identity
                // of a car whose handshake previously failed.
                unit.next_connection_roll = None;
                unit.failed_vehicle = None;
                unit.total_energy_delivered_kwh = (outlet.wh / 1000.) as f32;
                if outlet.charging
                    && let Some(contact) = &outlet.contact
                {
                    let prior = carry
                        .get(contact.visit.as_str())
                        .copied()
                        .unwrap_or_default();
                    let open = (outlet.wh - outlet.opening_wh) / 1000.;
                    unit.energy_delivered_kwh_today += (open - prior).max(0.) as f32;
                }
                Some(unit)
            })
            .collect()
    }

    pub(super) fn emit(&mut self, event: Transition) {
        self.world_mut()
            .resource_mut::<PendingEvents>()
            .0
            .push(event);
    }

    pub(super) fn sync_outlet(&mut self, outlet: usize, id: Entity) {
        self.world_mut()
            .resource_scope(|w, mut obs: Mut<Observations>| {
                w.resource_scope(|w, mut pending: Mut<PendingEvents>| {
                    let unit = w.entity(id);
                    obs.outlets[outlet].hardware(
                        unit.get::<Charger>().unwrap(),
                        unit.get::<Binding>().unwrap().expires,
                        unit.get::<OutletControl>().unwrap(),
                        &mut pending.0,
                    );
                });
            });
    }

    pub(super) fn reserve(
        &mut self,
        i: usize,
        reservation: &Reservation,
        replaces: Option<(usize, &Reservation)>,
    ) -> Result<(), &'static str> {
        let entity = self.entity(i)?;
        let obs = self.observations();
        let outlet = &obs.outlets[i];
        let charger = outlet.charger_id;
        if reservation.until <= self.tick()
            || reservation.id.trim().is_empty()
            || reservation.visit.trim().is_empty()
            || reservation.id.len() > 128
            || reservation.visit.len() > 128
        {
            return Err("invalid or expired reservation");
        }
        if let Some((from, expected)) = replaces {
            if obs.outlets[from].reservation.as_ref() != Some(expected)
                || expected.until <= self.tick()
            {
                return Err("stale reservation");
            }
        } else if outlet.reservation.as_ref() == Some(reservation) {
            return Ok(());
        }
        if obs
            .outlets
            .iter()
            .enumerate()
            .filter(|(index, _)| replaces.is_none_or(|(from, _)| from != *index))
            .filter_map(|(_, o)| o.reservation.as_ref())
            .any(|r| r.id == reservation.id || r.visit == reservation.visit)
        {
            return Err("conflicting reservation");
        }
        let unit = self
            .world()
            .get::<Charger>(entity)
            .ok_or("installation missing")?;
        let bay = self
            .site()
            .grid
            .get_tile(outlet.pad.0, outlet.pad.1)
            .and_then(|tile| tile.linked_parking_bay)
            .ok_or("missing bay")?;
        let renewing = replaces.is_some_and(|(from, _)| from == i);
        if obs.active.get(&reservation.visit).is_some_and(|v| {
            v.charger_id.is_some_and(|id| id != charger)
                || v.bay.is_some_and(|assigned| assigned != bay)
        }) {
            return Err("driver already assigned to another bay");
        }
        if (!renewing && outlet.status != ChargerStatus::Available)
            || !unit.can_book_token()
            || self.technician().blocks_charger(entity)
            || obs.active.iter().any(|(id, v)| {
                (!renewing || *id != reservation.visit)
                    && (v.charger_id == Some(charger) || v.bay == Some(bay))
            })
        {
            return Err("charger unavailable for reservation");
        }
        // Check both installations before publishing either side of the move.
        let previous = replaces
            .filter(|(from, _)| *from != i)
            .map(|(from, _)| self.entity(from).map(|unit| (from, unit)))
            .transpose()?;
        self.world_mut().resource_mut::<Observations>().outlets[i].reservation =
            Some(reservation.clone());
        self.emit(Transition::ReservationCreated {
            charger,
            reservation: reservation.clone(),
        });
        if let Some((from, unit)) = previous {
            self.world_mut()
                .resource_scope(|w, mut obs: Mut<Observations>| {
                    obs.outlets[from].end_reservation(
                        ReservationEnd::Cancelled,
                        &mut w.resource_mut::<PendingEvents>().0,
                    );
                });
            self.sync_outlet(from, unit);
        }
        self.sync_outlet(i, entity);
        Ok(())
    }

    pub(super) fn cancel_reservation(&mut self, i: usize, id: &str) -> Result<(), &'static str> {
        let entity = self.entity(i)?;
        if self.observations().outlets[i]
            .reservation
            .as_ref()
            .is_none_or(|r| r.id != id)
        {
            return Err("unknown reservation");
        }
        self.world_mut()
            .resource_scope(|w, mut obs: Mut<Observations>| {
                obs.outlets[i].end_reservation(
                    ReservationEnd::Cancelled,
                    &mut w.resource_mut::<PendingEvents>().0,
                );
            });
        self.sync_outlet(i, entity);
        Ok(())
    }

    /// The player's restart. It is the same physical restart as an OCPP
    /// reset: soft, or hard for a firmware fault. A charge in progress
    /// stops and is billed.
    pub(super) fn reset(&mut self, i: usize) -> Result<CommandStatus, &'static str> {
        let entity = self.entity(i)?;
        let unit = self
            .world()
            .get::<Charger>(entity)
            .ok_or("installation missing")?;
        self.power_cycle(i, unit.reboot_action().into())
    }

    /// Start the engine's restart. Whether it clears a software fault is
    /// rolled now and shown when it ends.
    pub(super) fn restart_controller(
        &mut self,
        entity: Entity,
        mode: ResetMode,
    ) -> Result<(), &'static str> {
        self.world_mut()
            .resource_scope(|world, mut rolls: Mut<FaultRolls>| {
                let mut unit = world
                    .get_mut::<Charger>(entity)
                    .ok_or("installation missing")?;
                if unit.reserved_for_service() || unit.isolated {
                    return Err("charger busy");
                }
                if unit.current_fault.is_some_and(|f| f.requires_technician()) {
                    return Err("technician required");
                }
                let action = mode.action();
                let charging = unit.is_charging;
                match unit
                    .begin_restart_with(action, action.restart_seconds(), || rolls.restart_roll())
                {
                    RemoteResult::Restarting => {
                        // As with an open breaker, the next step closes the meter of
                        // the interrupted charge and reports it.
                        unit.is_charging = charging;
                        Ok(())
                    }
                    RemoteResult::Offline => Err("charger offline"),
                    RemoteResult::CoolingDown => Err("reset on cooldown"),
                    _ => Err("reset unavailable"),
                }
            })
    }

    /// Withdraw a seated, unpowered lead via the passenger's normal return
    /// stroke. The engine retains contact until the latch physically opens.
    pub(super) fn unlock(&mut self, i: usize, attempt: AttemptId) -> Result<(), &'static str> {
        let id = self.entity(i)?;
        let w = self.world_mut();
        let c = w.get::<Charger>(id).ok_or("installation missing")?;
        if c.connectors.jammed || c.connectors.service || c.isolated {
            return Err("physical release blocked");
        }
        if c.is_charging || c.connectors.engaged.is_none() {
            return Err("requires unpowered contact");
        }
        let driver = w
            .query::<(Entity, &Driver, &ConnectorOperation)>()
            .iter(w)
            .find(|(_, d, op)| {
                op.charger == id
                    && op.phase == PlugPhase::Seated
                    && d.assigned_charger == Some(id)
                    && !matches!(
                        d.state,
                        DriverState::LeftAngry | DriverState::Complete | DriverState::Leaving
                    )
            })
            .map(|(entity, ..)| entity)
            .ok_or("already releasing")?;
        w.resource_scope(|w, mut site: Mut<StationSite>| {
            w.get_mut::<Driver>(driver)
                .unwrap()
                .dismiss(driver, &mut site.queue);
        });
        w.get_mut::<OutletControl>(id).unwrap().permit = None;
        self.resolve_admission(i, attempt, false);
        Ok(())
    }
}
