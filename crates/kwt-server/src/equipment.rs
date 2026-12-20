//! Apply equipment operations to the live station, using the same engine
//! checks and handoff mechanics as the game.
use super::*;
use kwt_engine::{control::OutletControl, faults::RemoteResult};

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
                        unit.get::<Binding>().unwrap(),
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
        if outlet.reservation.as_ref() == Some(reservation) {
            return Ok(());
        }
        if obs
            .outlets
            .iter()
            .filter_map(|o| o.reservation.as_ref())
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
        if outlet.status != ChargerStatus::Available
            || !unit.can_book()
            || self.technician().blocks_charger(entity)
            || obs
                .active
                .values()
                .any(|v| v.charger_id == Some(charger) || v.bay == Some(bay))
        {
            return Err("charger unavailable for reservation");
        }
        self.world_mut().resource_mut::<Observations>().outlets[i].reservation =
            Some(reservation.clone());
        self.emit(Transition::ReservationCreated {
            charger,
            reservation: reservation.clone(),
        });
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

    pub(super) fn reset(&mut self, i: usize) -> Result<(), &'static str> {
        let entity = self.entity(i)?;
        let outlet = &self.observations().outlets[i];
        let charger = outlet.charger_id;
        if outlet.charging || outlet.engaged.is_some() || outlet.restart.is_some() {
            return Err("charger busy");
        }
        self.restart_controller(entity, false)?;
        self.emit(Transition::ChargerReset { charger });
        self.sync_outlet(i, entity);
        Ok(())
    }

    pub(super) fn restart_controller(
        &mut self,
        entity: Entity,
        hard: bool,
    ) -> Result<(), &'static str> {
        let now = self.tick() as f32 / HZ as f32;
        let recovery = self.site().monitoring.remote_recovery.unwrap_or(1.);
        let mut unit = self
            .world_mut()
            .get_mut::<Charger>(entity)
            .ok_or("installation missing")?;
        if unit.reserved_for_service() || unit.isolated {
            return Err("charger busy");
        }
        if unit.current_fault.is_some_and(|f| f.requires_technician()) {
            return Err("technician required");
        }
        let action = if hard {
            kwt_engine::charger::RemoteAction::HardReboot
        } else {
            unit.reboot_action()
        };
        // The engine's reboot actions are deterministic. Remote commands
        // must not perturb the traffic RNG.
        match unit.remote_action(action, 0.) {
            RemoteResult::Cleared => unit.finish_reboot(now, recovery),
            RemoteResult::Healthy => {}
            RemoteResult::CoolingDown => return Err("reset on cooldown"),
            _ => return Err("reset unavailable"),
        }
        Ok(())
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
