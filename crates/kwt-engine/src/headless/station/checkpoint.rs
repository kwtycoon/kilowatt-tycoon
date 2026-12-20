//! A completed station interval. Entity numbers, indexes and renderer state
//! never cross the boundary. Rebuild the installation before binding visits.
use super::*;
use crate::{
    charger::{LoadPulse, PowerFlow, ServiceHold},
    control::{ImportLimit, OutletControl},
    driver::{Driver, VehicleMovement},
    energy::EnergyInterval,
    handling::{ConnectorOperation, Handoff, PlugPhase},
    metering::{BatteryCarry, CostCarry, DemandWindow, MeterCarry},
    session::OutletReceipt,
    technician::*,
    traffic::{Junction, PathfindCooldown, RerouteCooldown, VehicleFootprint},
};
use bevy_northstar::prelude::{
    AgentPos, Blocking, BlockingMap, NextPos, Path as Route, Pathfind, PathfindMode,
    PathfindingFailed, RerouteFailed,
};
use rand_chacha::ChaCha12Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const VERSION: u32 = 5;

/// The stream cursor counts 32-bit words, including a partially used block.
#[derive(Serialize, Deserialize)]
struct Stream {
    seed: [u8; 32],
    stream: u64,
    word: u128,
}
impl Stream {
    fn capture(r: &ChaCha12Rng) -> Self {
        Self {
            seed: r.get_seed(),
            stream: r.get_stream(),
            word: r.get_word_pos(),
        }
    }
    fn resume(self) -> ChaCha12Rng {
        let mut r = ChaCha12Rng::from_seed(self.seed);
        r.set_stream(self.stream);
        r.set_word_pos(self.word);
        r
    }
}

// Campaign saves omit live counters. Keep those fields here, separate from
// their long-lived save format.
#[derive(Serialize, Deserialize)]
struct MeterState {
    window: DemandWindow,
    carry: MeterCarry,
    cost: CostCarry,
    interval: Option<EnergyInterval>,
}

impl MeterState {
    fn capture(meter: &UtilityMeter) -> Self {
        Self {
            window: meter.window.clone(),
            carry: meter.carry.clone(),
            cost: meter.cost_carry.clone(),
            interval: meter.interval,
        }
    }

    fn restore(self, meter: &mut UtilityMeter) {
        meter.window = self.window;
        meter.carry = self.carry;
        meter.cost_carry = self.cost;
        meter.interval = self.interval;
    }
}

#[derive(Serialize, Deserialize)]
struct Unit {
    charger: Charger,
    binding: Binding,
    flow: PowerFlow,
    pulse: LoadPulse,
    receipt: Option<OutletReceipt>,
    opened: Option<f32>,
    profile: Option<f32>,
    isolated: bool,
    service: bool,
    after_visit: Option<ServiceHold>,
    interrupted: bool,
    instant: bool,
    previous: Option<u64>,
    control: Option<Control>,
}
#[derive(Serialize, Deserialize)]
struct Control {
    supervised: bool,
    permit: Option<(String, usize)>,
    ceiling_kw: Option<f32>,
    withdraw: bool,
}

#[derive(Serialize, Deserialize)]
struct Pose {
    cell: UVec3,
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}
impl Pose {
    fn read(e: &EntityRef) -> Self {
        let t = e.get::<Transform>().unwrap();
        Self {
            cell: e.get::<AgentPos>().unwrap().0,
            translation: t.translation,
            rotation: t.rotation,
            scale: t.scale,
        }
    }
    fn bundle(self) -> impl Bundle {
        (
            AgentPos(self.cell),
            Transform {
                translation: self.translation,
                rotation: self.rotation,
                scale: self.scale,
            },
        )
    }
}

#[derive(Serialize, Deserialize)]
struct Vehicle {
    driver: Driver,
    charger: Option<String>,
    movement: VehicleMovement,
    pose: Pose,
    goal: Option<UVec3>,
    path: Option<(Vec<UVec3>, u32)>,
    next: Option<UVec3>,
    blocking: bool,
    failed: bool,
    reroute_failed: bool,
    retry: Option<PathfindCooldown>,
    reroute: Option<RerouteCooldown>,
    stopped: Option<f32>,
    plug: Option<(String, PlugPhase)>,
    handoff: Option<Handoff>,
    rate: Option<AgreedRate>,
}

#[derive(Serialize, Deserialize)]
struct Worker {
    target: String,
    phase: TechnicianPhase,
    work_timer: f32,
    bay: Option<(i32, i32)>,
    movement: TechnicianMovement,
    walk: Option<(i32, i32)>,
    pose: Pose,
}

/// Host extensions are saved separately. Use a lossless serde codec (for
/// serde_json, enable float_roundtrip) so meter remainders survive restart.
#[derive(Serialize, Deserialize)]
pub struct StationCheckpoint {
    version: u32,
    layout_revision: [u8; 32],
    tick: u64,
    start: u32,
    clock: GameClock,
    site: StationSite,
    periods: Periods,
    meter: MeterState,
    closed: Vec<MeterState>,
    generated: f64,
    battery: BatteryCarry,
    cursor: (usize, usize),
    dc: Vec<String>,
    ac: Vec<String>,
    scripted: Stream,
    faults: Option<Stream>,
    limit: Option<ImportLimit>,
    units: Vec<Unit>,
    banks: Vec<Transformer>,
    vehicles: Vec<Vehicle>,
    service: ServiceState,
}

#[derive(Serialize, Deserialize)]
struct ServiceState {
    technician: TechnicianState,
    requests: Vec<RepairRequest<LabourPercent>>,
    worker: Option<Worker>,
    approach: Option<String>,
    manual: Option<String>,
}
impl StationCheckpoint {
    pub const VERSION: u32 = VERSION;
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn id(&self) -> SiteId {
        self.site.id
    }
    pub fn layout(&self) -> Layout {
        self.site.layout
    }
    pub fn start(&self) -> u32 {
        self.start
    }
}

impl Station {
    /// Capture only between steps, after the installation has been initialized.
    pub fn checkpoint(&mut self) -> Result<StationCheckpoint, String> {
        if self.tick == 0 {
            return Err("checkpoint requires a completed step".into());
        }
        let layout_revision = self.layout_revision;
        let periods = self.periods.clone();
        let (tick, start) = (self.tick, self.start);
        let w = self.world_mut();
        let mut drivers = w.query_filtered::<Entity, With<Driver>>();
        let mut workers = w.query_filtered::<Entity, With<Technician>>();
        let mut banks = w.query::<&Transformer>();
        let s = w.resource::<StationSite>();
        if s.meter.pending().is_some() {
            return Err("unfinished meter interval".into());
        }
        let cabinet = |e| {
            w.get::<Charger>(e)
                .map(|c| c.id.clone())
                .ok_or("missing cabinet")
        };
        let driver = |e| {
            w.get::<Driver>(e)
                .map(|d| d.id.clone())
                .ok_or("missing driver")
        };
        let mut units = Vec::new();
        for &(x, y) in &s.pads {
            let id = w
                .resource::<ChargerIndex>()
                .get_by_position(s.id, x, y)
                .ok_or("missing installation")?;
            let c = w.get::<Charger>(id).ok_or("missing charger")?;
            let control = w.get::<OutletControl>(id).map(|o| Control {
                supervised: o.supervised,
                ceiling_kw: o.ceiling_kw,
                withdraw: o.withdraw,
                // A permit for an occupant that has already left is expired.
                permit: o.permit.and_then(|(e, h)| driver(e).ok().map(|id| (id, h))),
            });
            units.push(Unit {
                charger: c.clone(),
                binding: w.get::<Binding>(id).unwrap().clone(),
                flow: c.flow,
                pulse: c.pulse,
                receipt: c.receipt.clone(),
                opened: c.opened_at,
                profile: c.profile_kw,
                isolated: c.isolated,
                service: c.connectors.service,
                after_visit: c.connectors.after_visit,
                interrupted: c.connectors.interrupted,
                instant: c.connectors.instant,
                previous: periods.previous.get(&id).copied(),
                control,
            });
        }
        let mut vehicles = Vec::new();
        for id in drivers.iter(w) {
            let e = w.entity(id);
            let d = e.get::<Driver>().unwrap();
            vehicles.push(Vehicle {
                driver: d.clone(),
                charger: d.assigned_charger.map(cabinet).transpose()?,
                movement: e.get::<VehicleMovement>().unwrap().clone(),
                pose: Pose::read(&e),
                goal: e.get::<Pathfind>().map(|p| p.goal),
                path: e
                    .get::<Route>()
                    .map(|p| (p.clone().into_iter().collect(), p.cost())),
                next: e.get::<NextPos>().map(|p| p.0),
                blocking: e.contains::<Blocking>(),
                failed: e.contains::<PathfindingFailed>(),
                reroute_failed: e.contains::<RerouteFailed>(),
                retry: e.get::<PathfindCooldown>().cloned(),
                reroute: e.get::<RerouteCooldown>().cloned(),
                stopped: w.resource::<Junction>().stopped.get(&id).copied(),
                plug: match e.get::<ConnectorOperation>() {
                    Some(op) => Some((cabinet(op.charger)?, op.phase)),
                    None => None,
                },
                handoff: e.get::<Handoff>().cloned(),
                rate: e.get::<AgreedRate>().cloned(),
            });
        }
        let worker = if let Some(id) = workers.iter(w).next() {
            let e = w.entity(id);
            let t = e.get::<Technician>().unwrap();
            Some(Worker {
                target: cabinet(t.target_charger)?,
                phase: t.phase,
                work_timer: t.work_timer,
                bay: t.target_bay,
                movement: e.get::<TechnicianMovement>().unwrap().clone(),
                walk: e.get::<TechnicianWalk>().map(|p| p.0),
                pose: Pose::read(&e),
            })
        } else {
            None
        };
        let technician = w.resource::<TechnicianState>().clone();
        let mut requests: Vec<_> = w.resource::<StationRepairs>().iter().cloned().collect();
        requests.sort_by_key(|r| r.id.0);
        Ok(StationCheckpoint {
            version: VERSION,
            layout_revision,
            tick,
            start,
            clock: w.resource::<GameClock>().clone(),
            site: s.clone(),
            closed: periods.iter().map(MeterState::capture).collect(),
            periods,
            meter: MeterState::capture(&s.meter),
            generated: s.solar.generated_carry,
            battery: s.battery.carry.clone(),
            cursor: (s.arrivals.next_driver_index, s.arrivals.next_event_index),
            dc: s
                .queue
                .dcfc_queue
                .iter()
                .copied()
                .map(driver)
                .collect::<Result<_, _>>()?,
            ac: s
                .queue
                .l2_queue
                .iter()
                .copied()
                .map(driver)
                .collect::<Result<_, _>>()?,
            scripted: Stream::capture(&w.resource::<ScriptRandom>().0),
            faults: w.resource::<FaultRolls>().0.as_ref().map(Stream::capture),
            limit: w.get_resource::<ImportLimit>().copied(),
            units,
            banks: banks.iter(w).cloned().collect(),
            vehicles,
            service: ServiceState {
                manual: technician.manual.map(cabinet).transpose()?,
                approach: w
                    .resource::<TechnicianApproach>()
                    .0
                    .map(cabinet)
                    .transpose()?,
                technician,
                requests,
                worker,
            },
        })
    }
}

impl Station {
    /// Restore into a fresh world. Never mutate a running station on failure.
    pub fn restore(maps: impl Into<Maps>, mut saved: StationCheckpoint) -> Result<Self, String> {
        if saved.version != VERSION {
            return Err(format!(
                "incompatible station checkpoint version {} (expected {VERSION})",
                saved.version
            ));
        }
        if saved.tick == 0
            || saved.start >= 86400
            || saved.closed.len() != saved.periods.len()
            || !saved.periods.valid_carry()
            || saved.cursor.0 > saved.site.arrivals.drivers.len()
            || saved.cursor.1 > saved.site.arrivals.scripted_events.len()
        {
            return Err("incompatible station checkpoint".into());
        }
        let id = saved.site.id;
        let mut station = Self::new(maps, id, saved.site.layout, saved.start, 0)?;
        if saved.layout_revision != station.layout_revision {
            return Err(format!(
                "{}: incompatible layout revision for {:?}",
                saved.site.layout.source().0,
                saved.site.layout
            ));
        }
        let installed = station.site();
        let a = &installed.grid;
        let b = &saved.site.grid;
        if !installation::same_lot(a, b) || saved.units.len() != saved.site.pads.len() {
            return Err("checkpoint does not match station layout".into());
        }
        if saved.site.installation == 0 {
            if installed.pads != saved.site.pads
                || (0..a.height)
                    .any(|y| (0..a.width).any(|x| a.get_content(x, y) != b.get_content(x, y)))
            {
                return Err("checkpoint does not match station layout".into());
            }
        } else {
            // The revision identifies the starter assets, not a frozen
            // equipment directory. Rebuild the saved lot before reconnecting
            // the first driver's attempt or any technician work orders.
            let pads = installation::pads(b);
            let ids: BTreeMap<_, _> = saved
                .site
                .pads
                .iter()
                .copied()
                .zip(saved.units.iter().map(|unit| unit.charger.id.clone()))
                .collect();
            if ids.len() != saved.units.len()
                || !ids.keys().copied().eq(pads)
                || ids
                    .values()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != ids.len()
            {
                return Err("invalid equipment directory".into());
            }
            station.site_mut().grid = b.clone();
            station.site_mut().pads.clone_from(&saved.site.pads);
            station.app.insert_resource(installation::UnitIds(ids));
        }

        // Initialize plugins, grid and component hooks with no customers and
        // zero elapsed time. The next update must be a normal service tick.
        let before = station.world().read_change_tick();
        station.app.update();
        let w = station.world_mut();
        let root = w
            .resource::<StationSite>()
            .root
            .ok_or("site not installed")?;
        let mut cabinets = BTreeMap::new();
        let mut controls = Vec::new();
        saved.periods.previous.clear();
        for (unit, &(x, y)) in saved.units.into_iter().zip(&saved.site.pads) {
            let e = w
                .resource::<ChargerIndex>()
                .get_by_position(id, x, y)
                .ok_or("uninstalled pad")?;
            let mut c = unit.charger;
            if c.grid_position != Some((x, y))
                || w.get::<Charger>(e)
                    .is_none_or(|old| old.id != c.id || old.charger_type != c.charger_type)
                || cabinets.insert(c.id.clone(), e).is_some()
            {
                return Err("incompatible charger".into());
            }
            c.flow = unit.flow;
            c.pulse = unit.pulse;
            c.receipt = unit.receipt;
            c.opened_at = unit.opened;
            c.profile_kw = unit.profile;
            c.isolated = unit.isolated;
            c.link = saved.site.radio.link(Some((x, y)));
            c.connectors.service = unit.service;
            c.connectors.after_visit = unit.after_visit;
            c.connectors.interrupted = unit.interrupted;
            c.connectors.instant = unit.instant;
            let now = saved.tick as f64 / crate::period::HZ as f64;
            if c.idle.is_some_and(|idle| !idle.valid_for(&c, now)) {
                return Err("incompatible idle charge and meter receipt".into());
            }
            if let Some(serial) = unit.previous {
                saved.periods.previous.insert(e, serial);
            }
            if let Some(control) = unit.control {
                controls.push((e, control));
            }
            *w.get_mut::<Charger>(e).unwrap() = c;
            w.entity_mut(e).insert(unit.binding);
        }
        let cabinet = |name: &str| {
            cabinets
                .get(name)
                .copied()
                .ok_or("unknown checkpoint charger")
        };
        let mut banks = w.query::<(Entity, &mut Transformer)>();
        if banks.iter(w).count() != saved.banks.len() {
            return Err("transformer count changed".into());
        }
        for bank in saved.banks {
            let (entity, mut installed) = banks
                .iter_mut(w)
                .find(|(_, t)| t.grid_pos == bank.grid_pos)
                .ok_or("missing transformer")?;
            let placement = saved
                .site
                .grid
                .transformers
                .iter_mut()
                .find(|p| p.pos == bank.grid_pos)
                .ok_or("missing transformer placement")?;
            placement.entity = Some(entity);
            *installed = bank;
        }

        let mut drivers = BTreeMap::new();
        for car in saved.vehicles {
            let (name, entity) = car.install(w, root, id, before, cabinet)?;
            if drivers.insert(name, entity).is_some() {
                return Err("duplicate visit".into());
            }
        }
        let visit = |name: String| {
            drivers
                .get(&name)
                .copied()
                .ok_or("unknown checkpoint visit")
        };
        saved.site.queue.dcfc_queue = saved.dc.into_iter().map(visit).collect::<Result<_, _>>()?;
        saved.site.queue.l2_queue = saved.ac.into_iter().map(visit).collect::<Result<_, _>>()?;
        for (e, c) in controls {
            let permit = match c.permit {
                Some((name, h)) => Some((visit(name)?, h)),
                None => None,
            };
            w.entity_mut(e).insert(OutletControl {
                permit,
                supervised: c.supervised,
                ceiling_kw: c.ceiling_kw,
                withdraw: c.withdraw,
            });
        }
        saved.service.install(w, root, id, cabinet)?;
        let s = &mut saved.site;
        s.root = Some(root);
        s.arrivals.next_driver_index = saved.cursor.0;
        s.arrivals.next_event_index = saved.cursor.1;
        saved.meter.restore(&mut s.meter);
        for (reading, meter) in saved.closed.into_iter().zip(&mut saved.periods.closed) {
            reading.restore(meter);
        }
        s.solar.generated_carry = saved.generated;
        s.battery.carry = saved.battery;
        w.insert_resource(saved.site);
        // Derive elapsed time and the last interval from the same fixed tick.
        saved
            .periods
            .sync_clock(&mut saved.clock, saved.tick, saved.start);
        w.insert_resource(saved.clock);
        let mut time = w.resource_mut::<Time>();
        let previous = crate::period::elapsed(saved.tick - 1);
        time.advance_by(previous);
        time.advance_by(crate::period::elapsed(saved.tick) - previous);
        w.insert_resource(ScriptRandom(saved.scripted.resume()));
        w.insert_resource(FaultRolls(saved.faults.map(Stream::resume)));
        if let Some(limit) = saved.limit {
            w.insert_resource(limit);
        }
        station.periods = saved.periods;
        station.tick = saved.tick;
        Ok(station)
    }
}

impl Vehicle {
    fn install(
        mut self,
        w: &mut World,
        root: Entity,
        id: SiteId,
        before: bevy::ecs::change_detection::Tick,
        cabinet: impl Fn(&str) -> Result<Entity, &'static str> + Copy,
    ) -> Result<(String, Entity), String> {
        let name = self.driver.id.clone();
        // Saves from before real batteries can ask for more than one holds.
        self.driver.fit_battery();
        self.driver.assigned_charger = self.charger.as_deref().map(cabinet).transpose()?;
        let footprint = VehicleFootprint {
            length_tiles: self.driver.vehicle_type.footprint_length_tiles(),
        };
        let cell = self.pose.cell;
        let mut e = w.spawn((
            ChildOf(root),
            self.driver,
            self.movement,
            footprint,
            self.pose.bundle(),
            BelongsToSite::new(id),
        ));
        let entity = e.id();

        if let Some(goal) = self.goal {
            e.insert(Pathfind::new(goal).mode(PathfindMode::AStar));
            // An existing path is already solved. Let Northstar see
            // Changed<Pathfind> only for outstanding route requests.
            if self.path.is_some() || self.failed {
                e.get_mut::<Pathfind>().unwrap().set_last_changed(before);
            }
        }
        if let Some((path, cost)) = self.path {
            e.insert(Route::new(path, cost));
        }
        if let Some(next) = self.next {
            e.insert(NextPos(next));
        }
        if self.failed {
            e.insert(PathfindingFailed);
        }
        if self.reroute_failed {
            e.insert(RerouteFailed);
        }
        if let Some(retry) = self.retry {
            e.insert(retry);
        }
        if let Some(retry) = self.reroute {
            e.insert(retry);
        }
        if let Some((name, phase)) = self.plug {
            e.insert(ConnectorOperation {
                charger: cabinet(&name)?,
                phase,
            });
        }
        if let Some(action) = self.handoff {
            e.insert(action);
        }
        if let Some(rate) = self.rate {
            e.insert(rate);
        }
        if self.blocking {
            e.insert(Blocking);
            w.resource_mut::<BlockingMap>().0.insert(cell, entity);
        }
        if let Some(t) = self.stopped {
            w.resource_mut::<Junction>().stopped.insert(entity, t);
        }

        Ok((name, entity))
    }
}

impl ServiceState {
    fn install(
        self,
        w: &mut World,
        root: Entity,
        id: SiteId,
        cabinet: impl Fn(&str) -> Result<Entity, &'static str> + Copy,
    ) -> Result<(), String> {
        let mut registry = StationRepairs::default();
        for mut request in self.requests {
            request.charger_entity = match cabinet(&request.charger_id) {
                Ok(id) => id,
                // A closed repair can outlive a cabinet that was sold.
                Err(_) if !request.status.is_open() => placeholder(),
                Err(e) => return Err(e.into()),
            };
            registry.restore(request);
        }
        use TechnicianMode::*;
        let mut tech = self.technician;
        match &mut tech.mode {
            EnRoute {
                charger_entity,
                request_id,
                ..
            }
            | WaitingAtSite {
                charger_entity,
                request_id,
                ..
            }
            | WalkingOnSite {
                charger_entity,
                request_id,
                ..
            }
            | Repairing {
                charger_entity,
                request_id,
                ..
            } => {
                *charger_entity = registry
                    .get(*request_id)
                    .ok_or("missing active request")?
                    .charger_entity;
            }
            Idle | LeavingSite { .. } => {}
        }
        for job in &mut tech.dispatch_queue {
            job.charger_entity = cabinet(&job.charger_id)?;
        }
        tech.manual = self.manual.as_deref().map(cabinet).transpose()?;
        w.resource_mut::<TechnicianApproach>().0 =
            self.approach.as_deref().map(cabinet).transpose()?;
        if let Some(t) = self.worker {
            let mut worker = w.spawn((
                ChildOf(root),
                BelongsToSite::new(id),
                t.pose.bundle(),
                t.movement,
                Technician {
                    target_charger: cabinet(&t.target)?,
                    phase: t.phase,
                    work_timer: t.work_timer,
                    target_bay: t.bay,
                },
            ));
            if let Some(dest) = t.walk {
                worker.insert(TechnicianWalk(dest));
            }
        }
        w.insert_resource(registry);
        w.insert_resource(tech);

        Ok(())
    }
}
