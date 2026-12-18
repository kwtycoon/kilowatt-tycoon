use super::*;
use kwt_engine::driver::{MovementPhase, VehicleMovement};
use kwt_engine::traffic::northstar_cleanup_exited;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub position: [f32; 2],
    pub heading: f32,
    pub speed: f32,
    pub movement: String,
    pub stage: String,
    pub bay: Option<(i32, i32)>,
    pub outlet: Option<usize>,
    pub kwh: f32,
    pub cursor: f32,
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
    #[serde(skip)]
    pub(super) register: kwt_engine::control::Register,
    #[serde(skip)]
    pub(super) metered_attempt: Option<u64>,
    pub opening_wh: f64,
    pub sale: Option<f32>,
    pub pad: (i32, i32),
    pub leads: Vec<ConnectorStandard>,
    pub rating: f32,
    pub kw: f32,
    pub wh: f64,
    pub revenue: f32,
    pub receipts: u64,
    pub attempt: u64,
    pub charging: bool,
    pub fault: Option<String>,
    pub limit: Option<f32>,
    pub engaged: Option<usize>,
    pub disabled: bool,
    pub jammed: bool,
}

#[derive(Resource, Default, Debug, PartialEq, Serialize)]
pub struct Observations {
    pub tick: u64,
    pub arrivals: usize,
    pub exits: usize,
    pub peak_queue: usize,
    pub active: BTreeMap<String, Visit>,
    pub outlets: Vec<Outlet>,
    pub trace: Vec<Event>,
}

pub(super) fn install(app: &mut App, units: Vec<(i32, i32)>) {
    let outlets = units
        .into_iter()
        .map(|pad| Outlet { pad, ..default() })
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
);

fn observe(
    mut obs: ResMut<Observations>,
    drivers: Query<ObservedDriver>,
    chargers: Query<(&Charger, &Binding, &kwt_engine::control::OutletControl)>,
) {
    obs.tick += 1;
    let tick = obs.tick;
    let first_event = obs.trace.len();
    let mut occupied = BTreeSet::new();
    let mut waiting = 0;
    for (d, motion, pos, op, handoff) in &drivers {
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
            speed: motion.rolling_speed,
            stage: stage.to_owned(),
            movement: format!("{:?}", motion.phase),
            bay: d.assigned_bay,
            outlet,
            kwh: d.charge_received_kwh,
            cursor: handoff.map_or(0., |h| h.cursor),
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
            let meter = &mut obs.outlets[outlet.expect("delivery without outlet")];
            if meter.metered_attempt != Some(meter.attempt) {
                meter.register.open(before);
                meter.metered_attempt = Some(meter.attempt);
            }
            meter.register.read(state.kwh);
            meter.wh = meter.register.wh;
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
    obs.peak_queue = obs.peak_queue.max(waiting);
    for (c, binding, control) in &chargers {
        let outlet = obs
            .outlets
            .iter_mut()
            .find(|o| Some(o.pad) == c.grid_position)
            .unwrap();
        if outlet.leads.is_empty() {
            outlet.rating = c.rated_power_kw;
            outlet.leads = (0..c.lead_count())
                .map(|i| c.lead_set().standard(i))
                .collect();
        }
        if outlet.attempt != binding.attempt {
            outlet.opening_wh = outlet.wh;
            outlet.attempt = binding.attempt;
        }
        outlet.charging = c.is_charging;
        outlet.fault = c.current_fault.map(|f| format!("{f:?}"));
        outlet.limit = control.ceiling_kw;
        outlet.kw = c.flow.output_kw;
        outlet.engaged = c.connectors.engaged;
        outlet.disabled = c.is_disabled;
        outlet.jammed = c.connectors.jammed;
        outlet.revenue = c.total_revenue;
        outlet.sale = c
            .receipt
            .as_ref()
            .filter(|r| r.serial != outlet.receipts)
            .map(|r| r.revenue);
        outlet.receipts = c.receipt.as_ref().map_or(0, |r| r.serial);
    }
}
