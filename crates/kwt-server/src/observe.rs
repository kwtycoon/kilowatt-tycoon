use super::*;
use kwt_engine::driver::{MovementPhase, VehicleMovement};
use kwt_engine::traffic::northstar_cleanup_exited;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub position: [f32; 2],
    pub heading: f32,
    #[serde(default)]
    pub vehicle: VehicleType,
    /// Make and model, which sets the battery and charging power.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_soc: Option<f32>,
    #[serde(default)]
    pub target_kwh: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_charge_kw: Option<f32>,
    #[serde(default)]
    pub inlet: Option<ConnectorStandard>,
    pub speed: f32,
    pub movement: String,
    pub stage: String,
    pub bay: Option<(i32, i32)>,
    pub outlet: Option<usize>,
    pub charger_id: Option<ChargerId>,
    pub kwh: f32,
    pub cursor: f32,
    /// Fraction along the engine's current connector stroke. Consumers can
    /// map it to walks of different lengths without running the latch.
    #[serde(default)]
    pub stage_progress: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub tick: u64,
    pub visit: String,
    #[serde(flatten)]
    pub state: Visit,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Outlet {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub constraints: BTreeMap<String, PowerConstraint>,
    pub charger_id: ChargerId,
    pub contact: Option<Contact>,
    /// The connected car's battery, as it last told the charger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soc_percent: Option<u8>,
    /// The player's pause belongs to one open sale. It leaves all other
    /// power policies intact and expires when this session closes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_session: Option<SessionId>,
    pub status: ChargerStatus,
    pub reservation: Option<Reservation>,
    pub limit_until: Option<u64>,
    pub(super) session_serial: u64,
    pub active_fault: Option<FaultType>,
    /// Advances when a new fault is visible on this installation, even for
    /// remote faults that never have a technician work order.
    #[serde(default)]
    pub fault_revision: u64,
    pub fault_reported: bool,
    #[serde(skip)]
    pub(super) register: kwt_engine::control::Register,
    #[serde(skip)]
    pub(super) metered_attempt: Option<u64>,
    /// The ledger tracks a physical installation even if an earlier
    /// outlet is removed. Initial sites keep their original sale keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) ledger_key: Option<String>,
    pub opening_wh: f64,
    pub sale: Option<f32>,
    pub pad: (i32, i32),
    pub leads: Vec<ConnectorStandard>,
    pub rating: f32,
    pub kw: f32,
    #[serde(default)]
    pub requested_kw: f32,
    pub wh: f64,
    pub revenue: f32,
    pub receipts: u64,
    pub attempt: u64,
    pub charging: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) remote_stop: bool,
    pub limit: Option<f32>,
    pub engaged: Option<usize>,
    pub disabled: bool,
    /// Physical handle position. A closed branch can still lack mains power.
    pub breaker_open: bool,
    /// Effective loss of supply, including a restart or open main.
    pub isolated: bool,
    /// No link to the management system, so no OCPP connection either.
    /// Charging carries on.
    pub offline: bool,
    pub restart: Option<Restart>,
    #[serde(default)]
    pub withdrawing: bool,
    #[serde(default)]
    pub finish: u8,
    #[serde(default)]
    pub awaiting_admission: bool,
    pub jammed: bool,
}

#[derive(Resource, Default, Debug, PartialEq, Serialize)]
pub struct Observations {
    pub tick: u64,
    pub main_breaker_open: bool,
    pub arrivals: usize,
    pub exits: usize,
    pub peak_queue: usize,
    pub active: BTreeMap<String, Visit>,
    pub outlets: Vec<Outlet>,
    pub trace: Vec<Event>,
}

impl Outlet {
    pub(super) fn installed(
        charger_id: ChargerId,
        grid: &kwt_engine::grid::SiteGrid,
        pad: (i32, i32),
    ) -> Self {
        match grid.get_tile(pad.0, pad.1).and_then(|t| t.charger_type) {
            Some(model) => Self::new(charger_id, pad, model.power_kw(), model.lead_set(), 0, 0.),
            None => Self {
                charger_id,
                pad,
                ..default()
            },
        }
    }
}

pub(super) fn install(app: &mut App, units: Vec<(i32, i32)>) {
    // A client may join at tick zero before the first observation system runs.
    let site = app.world().resource::<StationSite>();
    let outlets = units
        .into_iter()
        .enumerate()
        .map(|(i, pad)| {
            Outlet::installed(
                ChargerId {
                    location: site.id,
                    serial: i as u64 + 1,
                },
                &site.grid,
                pad,
            )
        })
        .collect();
    app.insert_resource(Observations {
        outlets,
        ..default()
    })
    .add_systems(
        Update,
        exits
            .after(kwt_engine::headless::StationPhase::Depart)
            .before(northstar_cleanup_exited)
            .in_set(GameSystemSet::MovementUpdate),
    )
    .add_systems(Last, observe);
}

fn exits(mut obs: ResMut<Observations>, drivers: Query<(&Driver, &VehicleMovement, &Transform)>) {
    for (driver, motion, pos) in &drivers {
        if motion.phase != MovementPhase::Exited {
            continue;
        }
        let mut state = obs.active.remove(&driver.id).expect("unobserved exit");
        state.position = pos.translation.truncate().to_array();
        state.stage = "exit".into();
        state.movement = "Exited".into();
        let tick = obs.tick + 1;
        obs.trace.push(Event {
            tick,
            visit: driver.id.clone(),
            state,
        });
        obs.exits += 1;
    }
}

type ObservedDriver<'a> = (
    &'a Driver,
    &'a VehicleMovement,
    &'a Transform,
    Option<&'a ConnectorOperation>,
    Option<&'a Handoff>,
    Option<&'a kwt_engine::headless::AgreedRate>,
);

fn observe(
    mut obs: ResMut<Observations>,
    drivers: Query<ObservedDriver>,
    site: Res<StationSite>,
    mut chargers: Query<(
        &Charger,
        &mut Binding,
        &mut kwt_engine::control::OutletControl,
    )>,
    index: Res<ChargerIndex>,
    mut pending: ResMut<PendingEvents>,
    mut reports: MessageReader<kwt_engine::lifecycle::ChargerFaultEvent>,
) {
    obs.tick += 1;
    let tick = obs.tick;
    let first_event = obs.trace.len();
    let mut occupied = BTreeSet::new();
    let mut waiting = 0;
    let mut rates = BTreeMap::new();
    for (d, motion, pos, op, handoff, contract) in &drivers {
        if d.reserves_bay(op.is_some())
            && let Some(bay) = d.assigned_bay
        {
            assert!(
                occupied.insert(bay),
                "two reservations at {bay:?} on tick {tick}"
            );
        }
        let stage = match (op, handoff) {
            (Some(op), Some(h)) => h.stage(op.phase),
            _ if d.state == DriverState::Queued => {
                waiting += 1;
                "queue"
            }
            _ if motion.phase == MovementPhase::Arriving => "drive",
            _ if motion.phase == MovementPhase::Parked => "park",
            _ => "depart",
        };
        let outlet = d
            .assigned_charger
            .and_then(|e| chargers.get(e).ok())
            .and_then(|(c, _, _)| {
                obs.outlets
                    .iter()
                    .position(|o| Some(o.pad) == c.grid_position)
            });
        let state = Visit {
            position: pos.translation.truncate().to_array(),
            heading: motion.target_rotation,
            vehicle: d.vehicle_type,
            model: d.model().name.into(),
            arrival_soc: d.arrival_soc,
            target_kwh: d.charge_needed_kwh,
            max_charge_kw: d.max_charge_kw,
            inlet: d.inlet,
            speed: motion.rolling_speed,
            stage: stage.to_owned(),
            movement: format!("{:?}", motion.phase),
            bay: d.assigned_bay,
            outlet,
            charger_id: outlet.map(|i| obs.outlets[i].charger_id),
            kwh: d.charge_received_kwh,
            cursor: handoff.map_or(0., |h| h.cursor),
            stage_progress: handoff.map_or(0., |h| {
                let t = h.timing;
                let (from, to) = match stage {
                    "parked" | "board" => (0., t.exit),
                    "approach" | "walk_back" => (t.exit, t.lift),
                    "lift" | "dock" => (t.lift, t.take),
                    "carry" => (t.take, t.cover),
                    "open_cover" => (t.cover, t.align),
                    "return_lead" => (t.take, t.align),
                    "insert" | "extract" => (t.align, t.seat),
                    _ => (t.seat, t.end),
                };
                ((h.cursor - from) / (to - from).max(f32::EPSILON)).clamp(0., 1.)
            }),
        };
        let old = obs.active.insert(d.id.clone(), state.clone());
        if old.is_none() {
            obs.arrivals += 1;
        }
        let before = old.as_ref().map_or(0., |s| s.kwh);
        if state.kwh > before {
            assert!(
                op.is_some_and(|op| old.as_ref().is_some_and(|v| v.stage == "seated")
                    && chargers
                        .get(op.charger)
                        .is_ok_and(|(c, _, _)| c.connectors.engaged.is_some())),
                "delivery before contact at {tick} {op:?} {old:?}"
            );
            let index = outlet.expect("delivery without outlet");
            let meter = &mut obs.outlets[index];
            // Use the interval fixed by dispatch, even if this step crossed a
            // tariff boundary. The advertised price now applies to the next step.
            let rate = match contract {
                Some(contract) => EnergyRate {
                    mode: None,
                    price_per_kwh: contract.price,
                },
                None => EnergyRate {
                    mode: Some(site.pricing.mode),
                    price_per_kwh: site
                        .meter
                        .interval
                        .expect("delivery without dispatch")
                        .retail_price,
                },
            };
            rates.insert(index, rate);
            meter.deliver(before, state.kwh);
            meter.soc_percent = Some(d.battery().percent());
        }
        if old.as_ref().is_none_or(|s| {
            s.stage != stage
                || s.movement != state.movement
                || s.bay != state.bay
                || (s.kwh == 0. && state.kwh > 0.)
                || (s.kwh < d.charge_needed_kwh && state.kwh >= d.charge_needed_kwh)
        }) {
            obs.trace.push(Event {
                tick,
                visit: d.id.clone(),
                state,
            });
        }
    }
    // Report ongoing handoffs before movement transitions on the same tick.
    // Host components can otherwise change the ECS iteration order.
    obs.trace[first_event..].sort_unstable_by(|a, b| {
        (a.state.cursor == 0., &a.visit).cmp(&(b.state.cursor == 0., &b.visit))
    });
    // An instant repair in the engine's wear/detection pass can leave no
    // fault on the unit by Last. The actual message preserves both edges.
    let auto_repairs: BTreeMap<_, _> = reports
        .read()
        .filter(|report| report.auto_remediated)
        .map(|report| (report.charger_entity, report.fault_type))
        .collect();
    obs.peak_queue = obs.peak_queue.max(waiting);
    for (i, outlet) in obs.outlets.iter_mut().enumerate() {
        let (x, y) = outlet.pad;
        let id = index
            .get_by_position(outlet.charger_id.location, x, y)
            .expect("installed pad");
        let (c, mut binding, mut control) = chargers.get_mut(id).expect("configured cabinet");
        outlet.begin_attempt(binding.attempt);
        if let Some(head) = c.connectors.engaged
            && outlet.contact.is_none()
            && let Some((driver, ..)) = drivers.iter().find(|(_, _, _, op, _, _)| {
                op.is_some_and(|op| op.charger == id && op.phase == PlugPhase::Seated)
            })
        {
            outlet.connect(
                &driver.id,
                (!driver.evcc_id.is_empty()).then_some(driver.evcc_id.as_str()),
                head,
                control.supervised,
                tick,
                &mut pending.0,
            );
            outlet.soc_percent = Some(driver.battery().percent());
        }
        outlet.read_meter(c, rates.get(&i).copied(), None, &mut pending.0);
        if let Some(&fault) = auto_repairs.get(&id)
            && outlet.active_fault != Some(fault)
        {
            let charger = outlet.charger_id;
            pending.0.push(Transition::FaultRaised { charger, fault });
            pending.0.push(Transition::FaultCleared {
                charger,
                fault,
                reported: false,
            });
        }
        if !outlet.charging {
            let before = outlet.constraints.len();
            outlet
                .constraints
                .retain(|name, _| !name.starts_with(SESSION_PREFIX));
            if outlet.paused_session.take().is_some() || before != outlet.constraints.len() {
                (control.ceiling_kw, binding.expires) = outlet.effective_limit();
            }
        }
        outlet.hardware(c, binding.expires, &control, &mut pending.0);
    }
}
