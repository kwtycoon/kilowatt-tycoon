//! Parking, connecting, queue promotion and recovery after a fault.
use super::selection::{collect_charger_candidates, find_best_alternative_charger};
use super::*;
use crate::{
    charger::ChargerType,
    charging::OutletUpdate,
    driver::{ChargingSession, ConnectorOperation, FaultRetry, PlugPhase, VehicleMovement},
    faults::{ConnectionResult, Handshake},
    session::Progress,
    technician::TechnicianState,
};
use bevy::ecs::system::SystemParam;
use bevy_northstar::prelude::*;
/// Opt in only when a system will drive each plug operation to completion.
/// The 2D game and legacy fixtures retain instantaneous handoffs.
#[derive(Resource)]
pub struct PhysicalConnections;

#[derive(bevy::ecs::system::SystemParam)]
pub struct Connections<'w, 's> {
    control: Query<'w, 's, &'static crate::control::OutletControl>,
    physical: Option<Res<'w, PhysicalConnections>>,
    holds: Option<Res<'w, crate::control::VisitHolds>>,
    active: Query<'w, 's, &'static ConnectorOperation>,
}

impl Connections<'_, '_> {
    fn allows(&self, charger: Entity, visit: &str) -> bool {
        self.holds
            .as_ref()
            .is_none_or(|holds| holds.allows(charger, visit))
    }

    /// Supervised arrivals still need an explicit permit after seating
    /// the lead. A roaming app is the other supported token path.
    fn accepts<O>(&self, charger: Entity, unit: &Charger<O>, driver: &Driver) -> bool {
        unit.can_accept_driver()
            || (unit.accepts_token()
                && (driver.is_roaming || self.control.get(charger).is_ok_and(|c| c.supervised)))
    }

    fn ready<O>(
        &self,
        commands: &mut Commands,
        driver: Entity,
        charger: Entity,
        unit: &mut Charger<O>,
        port: VehiclePort,
        maintenance: f32,
    ) -> bool {
        let Some(head) = unit.head_for(port) else {
            return false;
        };
        if self.physical.is_none() {
            unit.mate_connector(head, maintenance);
            unit.connectors.instant = true;
            return true;
        }
        if let Ok(operation) = self.active.get(driver) {
            return operation.charger == charger && operation.phase == PlugPhase::Seated;
        }
        commands.entity(driver).try_insert(ConnectorOperation {
            charger,
            phase: PlugPhase::Fitting,
        });
        false
    }

    /// All three paths keep their original system phase. Only this decision
    /// can turn physical contact into a customer power request.
    #[allow(clippy::too_many_arguments)]
    fn start<O>(
        &self,
        commands: &mut Commands,
        occupant: Entity,
        driver: &mut Driver,
        charger: Entity,
        unit: &mut Charger<O>,
        maintenance: f32,
        (time, total_time): (f32, f32),
    ) -> bool {
        if !self.allows(charger, &driver.id) {
            return false;
        }
        if let Handshake::Unplug { fails } = driver.handshake {
            if self.attached(occupant) {
                return false;
            }
            driver.handshake = Handshake::Replug { fails };
        }
        if !self.ready(
            commands,
            occupant,
            charger,
            unit,
            driver.port(),
            maintenance,
        ) {
            return false;
        }
        if let Ok(control) = self.control.get(charger)
            && !control.admits(occupant, unit.connectors.engaged)
        {
            return false;
        }
        match unit.handshake(driver, total_time) {
            ConnectionResult::Ready => {}
            ConnectionResult::Waiting => return false,
            result @ (ConnectionResult::Faulted | ConnectionResult::Rejected) => {
                if result == ConnectionResult::Faulted {
                    commands.write_message(ChargerFaultEvent {
                        charger_entity: charger,
                        charger_id: unit.id.clone(),
                        fault_type: crate::charger::FaultType::CommunicationError,
                        auto_remediated: false,
                    });
                }
                if driver.state == DriverState::LeftAngry {
                    commands.write_message(driver.departure(occupant, 0.));
                }
                return false;
            }
        }
        driver.state = DriverState::Charging;
        unit.is_charging = true;
        unit.session_start_game_time = Some(time);
        unit.requested_power_kw = driver.requested_kw(unit);
        true
    }

    pub fn attached(&self, id: Entity) -> bool {
        self.active.contains(id)
    }
    pub fn busy(&self, driver: Entity) -> bool {
        self.active
            .get(driver)
            .is_ok_and(|op| op.phase != PlugPhase::Seated)
    }
}

type PatienceDriver<F> = (
    Entity,
    &'static mut Driver,
    &'static mut VehicleMovement,
    Option<&'static ChargingSession>,
    &'static BelongsToSite,
    Option<&'static F>,
);

/// A timeout closes an active meter before departure. Waiting drivers have
/// no meter and must never stop another car charging at their assigned bay.
#[derive(SystemParam)]
pub struct Patience<'w, 's, O: Send + Sync + 'static, F: Component> {
    connections: Connections<'w, 's>,
    drivers: Query<'w, 's, PatienceDriver<F>>,
    chargers: Query<'w, 's, &'static mut Charger<O>>,
    left: MessageWriter<'w, DriverLeftEvent>,
}

impl<O: Send + Sync + 'static, F: Component> Patience<'_, '_, O, F> {
    pub fn advance<S: VisitSites>(
        mut self,
        sites: &mut S,
        seconds: f32,
        manoeuvre_seconds: f32,
        factor: impl Fn(&S, SiteId) -> Option<f32>,
        mut on_timeout: impl FnMut(&mut S, SiteId, Option<OutletUpdate<O, F>>) -> f32,
    ) {
        for (entity, mut driver, mut movement, session, owner, contract) in &mut self.drivers {
            if self.connections.busy(entity) {
                continue;
            }
            let Some(multiplier) = factor(sites, owner.site_id) else {
                continue;
            };
            let ratio = session
                .and_then(|s| self.chargers.get(s.charger_entity).ok())
                .filter(|c| c.requested_power_kw > 0.)
                .map_or(1., |c| c.allocated_power_kw / c.requested_power_kw);
            if !driver.patience_expired(seconds / 60., manoeuvre_seconds, multiplier, ratio) {
                continue;
            }
            let mut outlet = driver
                .assigned_charger
                .filter(|_| driver.state == DriverState::Charging)
                .and_then(|e| self.chargers.get_mut(e).ok().map(|c| (e, c)));
            let sale = outlet.as_mut().and_then(|(charger_entity, charger)| {
                if driver.unbilled_kwh() <= 0. {
                    charger.stop_session();
                    return None;
                }
                charger.connectors.interrupted = true;
                Some(OutletUpdate {
                    driver_entity: entity,
                    charger_entity: *charger_entity,
                    driver: &mut driver,
                    charger,
                    contract,
                    progress: Progress::Interrupted,
                })
            });
            let revenue = on_timeout(sites, owner.site_id, sale);
            if let Some(site) = sites.visit_site(owner.site_id) {
                let mut departure = driver.abandon(
                    entity,
                    &mut movement,
                    site.queue,
                    self.connections.attached(entity),
                );
                departure.revenue = revenue;
                self.left.write(departure);
            }
        }
    }
}

pub struct VisitSite<'a> {
    pub parking: Parking<'a>,
    pub queue: &'a mut ChargerQueue,
    pub maintenance: f32,
}
pub trait VisitSites {
    fn visit_site(&mut self, id: SiteId) -> Option<VisitSite<'_>>;
}
#[derive(SystemParam)]
pub struct Visits<'w, 's, O: Send + Sync + 'static> {
    commands: Commands<'w, 's>,
    connections: Connections<'w, 's>,
    drivers: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Driver,
            &'static mut VehicleMovement,
            &'static BelongsToSite,
        ),
    >,
    chargers: Query<'w, 's, (Entity, &'static mut Charger<O>, &'static BelongsToSite)>,
    tech_state: Res<'w, TechnicianState>,
}

fn switch(
    commands: &mut Commands,
    id: Entity,
    driver: &mut Driver,
    movement: &mut VehicleMovement,
    entity: Entity,
    bay: Tile,
) {
    driver.assigned_charger = Some(entity);
    driver.assigned_bay = Some(bay);
    driver.just_switched_charger = true;
    driver.handshake = Handshake::Initial;
    driver.state = DriverState::Arriving;
    driver.zero_power_seconds = 0.;
    movement.phase = MovementPhase::Arriving;
    commands
        .entity(id)
        .try_insert(Pathfind::new_2d(bay.0 as u32, bay.1 as u32).mode(PathfindMode::AStar));
}

impl<O: Send + Sync + 'static> Visits<'_, '_, O> {
    fn reservations(&self) -> Vec<(SiteId, Tile)> {
        self.drivers
            .iter()
            .filter(|(id, d, _, _)| d.reserves_bay(self.connections.attached(*id)))
            .filter_map(|(_, d, _, owner)| d.assigned_bay.map(|bay| (owner.site_id, bay)))
            .collect()
    }

    /// Resolve the installation again on arrival. A previous unit may have
    /// been sold, or the new unit may have an incompatible connector.
    pub fn arrive(
        &mut self,
        sites: &mut impl VisitSites,
        index: &ChargerIndex,
        now: f32,
        total_time: f32,
        admitted: impl Fn(Entity) -> bool,
        faults: &mut MessageWriter<ChargerFaultEvent>,
    ) {
        let mut occupied = self.reservations();
        let Self {
            commands,
            connections,
            drivers,
            chargers,
            tech_state,
        } = self;
        for (id, mut driver, mut movement, owner) in drivers.iter_mut() {
            if driver.state != DriverState::Arriving
                || movement.phase != MovementPhase::Parked
                || connections.busy(id)
                || !admitted(id)
            {
                continue;
            }
            let Some(site) = sites.visit_site(owner.site_id) else {
                continue;
            };
            if driver.waiting_tile.is_some() && driver.assigned_bay.is_none() {
                site.queue.join(id, &mut driver);
                continue;
            }
            driver.assigned_charger = match driver.assigned_bay {
                Some(bay) => site.parking.charger_at_bay(index, bay),
                None => driver.assigned_charger,
            }
            .filter(|&e| {
                chargers.get(e).is_ok_and(|(_, c, b)| {
                    b.site_id == owner.site_id && c.head_for(driver.port()).is_some()
                })
            });
            let Some(entity) = driver.assigned_charger else {
                if driver.assigned_bay.is_some() {
                    driver.state = DriverState::WaitingForCharger;
                } else {
                    site.queue.join(id, &mut driver);
                }
                continue;
            };
            let Ok((_, mut unit, _)) = chargers.get_mut(entity) else {
                continue;
            };
            if tech_state.blocks_charger(entity) {
                driver.state = DriverState::Frustrated;
                driver.patience -= 30.;
            } else if connections.accepts(entity, &unit, &driver) {
                connections.start(
                    commands,
                    id,
                    &mut driver,
                    entity,
                    &mut unit,
                    site.maintenance,
                    (now, total_time),
                );
            } else if unit.self_test.is_some() {
                continue;
            } else if let Some(fault_type) = unit.current_fault {
                driver.state = DriverState::Frustrated;
                driver.patience -= 30.;
                if !unit.fault_discovered {
                    unit.report_fault(total_time);
                    faults.write(ChargerFaultEvent {
                        charger_entity: entity,
                        charger_id: unit.id.clone(),
                        fault_type,
                        auto_remediated: false,
                    });
                }
            } else if !connections.attached(id) {
                let candidates = collect_charger_candidates(chargers, connections.holds.as_deref());
                if let Some((alt, bay)) = find_best_alternative_charger(
                    candidates.iter().filter(|candidate| {
                        chargers.get(candidate.entity).is_ok_and(|(_, c, _)| {
                            connections.accepts(candidate.entity, c, &driver)
                        })
                    }),
                    owner.site_id,
                    driver.port(),
                    Some(entity),
                    tech_state,
                    &occupied,
                    site.parking.grid,
                ) {
                    occupied.push((owner.site_id, bay));
                    switch(commands, id, &mut driver, &mut movement, alt, bay);
                } else {
                    site.queue.join(id, &mut driver);
                }
            }
        }
    }

    /// Promote a waiting driver to a bay or start service in place.
    pub fn promote(&mut self, site: VisitSite, time: (f32, f32)) {
        let Self {
            commands,
            connections,
            drivers,
            chargers,
            tech_state,
        } = self;
        // Pre-collect occupied bays from all active drivers at this site.
        let mut occupied_bays: Vec<(i32, i32)> = drivers
            .iter()
            .filter(|(_, _, _, b)| b.site_id == site.parking.id)
            .filter(|(id, d, _, _)| d.reserves_bay(connections.active.contains(*id)))
            .filter_map(|(_, d, _, _)| d.assigned_bay)
            .collect();

        for (charger_entity, mut charger, charger_belongs) in chargers.iter_mut() {
            if charger_belongs.site_id != site.parking.id {
                continue;
            }

            if !charger.can_book_token() {
                continue;
            }

            if tech_state.blocks_charger(charger_entity) {
                continue;
            }

            let charger_type = charger.charger_type;
            let queue = match charger_type {
                ChargerType::DcFast => &site.queue.dcfc_queue,
                ChargerType::AcLevel2 => &site.queue.l2_queue,
            };
            let Some(bay) = charger
                .grid_position
                .and_then(|(x, y)| site.parking.grid.get_tile(x, y)?.linked_parking_bay)
            else {
                continue;
            };
            let content = site.parking.grid.get_content(bay.0, bay.1);
            // FIFO among drivers who can actually reach this connector. A boat in
            // the first position must never stop a waiting RV taking a free bay.
            let queue_driver = queue.iter().copied().find(|&e| {
                drivers.get(e).is_ok_and(|(_, d, _, owner)| {
                    owner.site_id == site.parking.id
                        && d.state == DriverState::Queued
                        && connections.allows(charger_entity, &d.id)
                        && connections.accepts(charger_entity, &charger, d)
                        && charger.head_for(d.port()).is_some()
                        && content.accepts_vehicle(d.vehicle_type)
                        && (d.waiting_tile.is_some() || d.assigned_bay == Some(bay))
                })
            });

            let Some(driver_entity) = queue_driver else {
                continue;
            };
            let Ok((_, mut driver, mut movement, _)) = drivers.get_mut(driver_entity) else {
                continue;
            };

            if driver.waiting_tile.is_some() {
                if occupied_bays.contains(&bay) {
                    continue;
                }
                driver.assigned_bay = Some(bay);
                driver.waiting_tile = None;
                driver.assigned_charger = Some(charger_entity);
                driver.state = DriverState::Arriving;
                movement.phase = MovementPhase::Arriving;
                commands.entity(driver_entity).try_insert(
                    Pathfind::new_2d(bay.0 as u32, bay.1 as u32).mode(PathfindMode::AStar),
                );
                occupied_bays.push(bay);
            } else {
                driver.assigned_charger = Some(charger_entity);
                if !connections.start(
                    commands,
                    driver_entity,
                    &mut driver,
                    charger_entity,
                    &mut charger,
                    site.maintenance,
                    time,
                ) {
                    if driver.state != DriverState::Queued {
                        site.queue.leave_all_queues(driver_entity);
                    }
                    continue;
                }
            }
            site.queue.leave_all_queues(driver_entity);
        }
    }

    /// A repair or compatible replacement in the reserved bay takes
    /// precedence over rerouting. Delivered energy follows the driver.
    pub fn recover(
        &mut self,
        sites: &mut impl VisitSites,
        index: &ChargerIndex,
        time: (f32, f32),
        delta: f32,
        left: &mut MessageWriter<DriverLeftEvent>,
        mut failed: impl FnMut(),
    ) {
        let mut occupied = self.reservations();
        let Self {
            commands,
            connections,
            drivers,
            chargers,
            tech_state,
        } = self;
        let candidates = collect_charger_candidates(chargers, connections.holds.as_deref());
        for (id, mut driver, mut movement, owner) in drivers.iter_mut() {
            let frustrated = driver.state == DriverState::Frustrated;
            if (!frustrated && driver.state != DriverState::WaitingForCharger)
                || connections.busy(id)
            {
                continue;
            }
            let Some(site) = sites.visit_site(owner.site_id) else {
                continue;
            };
            // Billed for a charge a fault ended. One look for another free
            // charger, once the lead is back on the old one, then home.
            if driver.seeking_after_fault() {
                if connections.attached(id) {
                    continue;
                }
                let alternative = find_best_alternative_charger(
                    candidates.iter().filter(|candidate| {
                        chargers.get(candidate.entity).is_ok_and(|(_, c, _)| {
                            connections.accepts(candidate.entity, c, &driver)
                        })
                    }),
                    owner.site_id,
                    driver.port(),
                    driver.assigned_charger,
                    tech_state,
                    &occupied,
                    site.parking.grid,
                )
                .filter(|(alt, _)| chargers.get(*alt).is_ok_and(|(_, c, _)| c.can_book_token()));
                if let Some((alt, bay)) = alternative {
                    occupied.push((owner.site_id, bay));
                    switch(commands, id, &mut driver, &mut movement, alt, bay);
                    driver.fault_retry = FaultRetry::Moved;
                } else {
                    driver.fault_retry = FaultRetry::Moved;
                    left.write(driver.abandon(id, &mut movement, site.queue, false));
                    failed();
                }
                continue;
            }
            if frustrated {
                driver.patience -= delta * 2.;
            }
            if driver.assigned_charger.is_none_or(|e| {
                !chargers
                    .get(e)
                    .is_ok_and(|(_, _, b)| b.site_id == owner.site_id)
            }) {
                driver.assigned_charger = driver
                    .assigned_bay
                    .and_then(|bay| site.parking.charger_at_bay(index, bay))
                    .filter(|&e| {
                        chargers.get(e).is_ok_and(|(_, c, b)| {
                            b.site_id == owner.site_id && c.head_for(driver.port()).is_some()
                        })
                    });
            }
            if let Some(entity) = driver.assigned_charger
                && let Ok((_, mut unit, _)) = chargers.get_mut(entity)
                && (unit.current_fault.is_none() || connections.accepts(entity, &unit, &driver))
                && !unit.is_disabled
                && !tech_state.blocks_charger(entity)
            {
                if connections.accepts(entity, &unit, &driver)
                    && connections.start(
                        commands,
                        id,
                        &mut driver,
                        entity,
                        &mut unit,
                        site.maintenance,
                        time,
                    )
                {
                    driver.zero_power_seconds = 0.;
                    if frustrated {
                        driver.patience += 10.;
                    }
                }
                continue;
            }
            // Return the old lead before moving the car.
            if connections.attached(id) {
                continue;
            }
            let alternative = find_best_alternative_charger(
                candidates.iter().filter(|candidate| {
                    chargers
                        .get(candidate.entity)
                        .is_ok_and(|(_, c, _)| connections.accepts(candidate.entity, c, &driver))
                }),
                owner.site_id,
                driver.port(),
                driver.assigned_charger,
                tech_state,
                &occupied,
                site.parking.grid,
            );
            if let Some((alt, bay)) = alternative
                && chargers.get(alt).is_ok_and(|(_, c, _)| c.can_book_token())
            {
                if let Some(old) = driver.assigned_charger
                    && let Ok((_, mut unit, _)) = chargers.get_mut(old)
                {
                    unit.stop_session();
                }
                occupied.push((owner.site_id, bay));
                switch(commands, id, &mut driver, &mut movement, alt, bay);
                if frustrated {
                    driver.patience += 5.;
                }
            } else if driver.patience <= 0. {
                if let Some(e) = driver.assigned_charger
                    && let Ok((_, mut unit, _)) = chargers.get_mut(e)
                {
                    unit.stop_session();
                }
                left.write(driver.abandon(id, &mut movement, site.queue, false));
                failed();
            }
        }
    }
}
