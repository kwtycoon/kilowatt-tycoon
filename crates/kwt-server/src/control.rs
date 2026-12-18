//! Host-side application of validated inputs between completed intervals.
use super::*;

use kwt_engine::control::OutletControl;

/// Wire IDs are bound to a physical attempt by the adapter. An attempt
/// number is local to a site and changes on every new fitting.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
    ZoneChange {
        seconds: i32,
    },
    Price {
        price: f32,
    },
    Import {
        kw: Option<f32>,
        until: Option<u64>,
    },
    Limit {
        outlet: usize,
        kw: Option<f32>,
        until: Option<u64>,
    },
    Availability {
        outlet: usize,
        enabled: bool,
    },
    Admission {
        outlet: usize,
        visit: String,
        attempt: u64,
        allow: bool,
    },
    Stop {
        outlet: usize,
        attempt: u64,
    },
    Fault {
        outlet: usize,
    },
    Jam {
        outlet: usize,
    },
}

pub(super) fn configure(
    mut commands: Commands,
    chargers: Query<Entity, (Added<Charger>, Without<OutletControl>)>,
    mode: Res<Mode>,
) {
    for id in &chargers {
        commands.entity(id).insert(OutletControl {
            supervised: mode.0,
            ..default()
        });
    }
}

#[derive(Resource)]
pub(super) struct Mode(pub bool);

pub(super) fn refresh(
    obs: Res<Observations>,
    mut units: Query<(&mut Charger, &mut Binding, &mut OutletControl)>,
) {
    for (mut c, mut binding, mut control) in &mut units {
        if binding.expires.is_some_and(|end| obs.tick >= end) {
            control.ceiling_kw = None;
            binding.expires = None;
        }
        if c.connectors.engaged.is_none() {
            control.permit = None;
            if control.withdraw {
                c.is_disabled = true;
            }
        }
    }
}

impl Station {
    pub(super) fn entity(&self, outlet: usize) -> Result<Entity, &'static str> {
        let (x, y) = self
            .observations()
            .outlets
            .get(outlet)
            .ok_or("unknown outlet")?
            .pad;
        self.engine
            .world()
            .resource::<ChargerIndex>()
            .get_by_position(self.site().id, x, y)
            .ok_or("installation missing")
    }

    pub fn apply(&mut self, input: &Input) -> Result<(), &'static str> {
        use Input::*;
        let tick = self.tick();
        let outlet = match *input {
            ZoneChange { seconds } => {
                self.config.start = self.engine.change_offset(seconds)?;
                return Ok(());
            }
            Price { price } => {
                if !(0.1..=2.).contains(&price) {
                    return Err("invalid price");
                }
                self.set_price(price);
                return Ok(());
            }
            Import { kw, until } => {
                if kw.is_some_and(|v| !v.is_finite() || v < 0.)
                    || until.is_some_and(|end| end <= tick)
                {
                    return Err("invalid import constraint");
                }
                self.engine
                    .world_mut()
                    .insert_resource(kwt_engine::control::ImportLimit { kw, until });
                return Ok(());
            }
            Limit { outlet, .. }
            | Availability { outlet, .. }
            | Admission { outlet, .. }
            | Stop { outlet, .. }
            | Fault { outlet }
            | Jam { outlet } => outlet,
        };
        let id = self.entity(outlet)?;
        let w = self.engine.world_mut();
        let c = w.get::<Charger>(id).unwrap();
        match *input {
            ZoneChange { .. } | Price { .. } | Import { .. } => unreachable!(),
            Limit { kw, until, .. } => {
                if kw.is_some_and(|k| !k.is_finite() || k < 0.)
                    || until.is_some_and(|end| end <= tick)
                {
                    return Err("invalid or expired limit");
                }
                w.get_mut::<OutletControl>(id).unwrap().ceiling_kw = kw;
                w.get_mut::<Binding>(id).unwrap().expires = until;
            }
            Availability { enabled, .. } => {
                let idle = !c.is_charging && c.connectors.engaged.is_none();
                w.get_mut::<OutletControl>(id).unwrap().withdraw = !enabled;
                if enabled || idle {
                    w.get_mut::<Charger>(id).unwrap().is_disabled = !enabled;
                }
            }
            Admission {
                ref visit,
                attempt,
                allow,
                ..
            } => {
                let head = c.connectors.engaged.ok_or("no contact")?;
                let control = w.get::<OutletControl>(id).unwrap();
                if !control.supervised
                    || control.permit.is_some()
                    || c.is_charging
                    || w.get::<Binding>(id).unwrap().attempt != attempt
                    || (allow && (control.withdraw || !c.can_book()))
                {
                    return Err("stale or blocked start");
                }
                let entity = w
                    .query::<(Entity, &Driver, &ConnectorOperation)>()
                    .iter(w)
                    .find(|(_, d, op)| {
                        d.id == *visit
                            && !matches!(
                                d.state,
                                DriverState::LeftAngry
                                    | DriverState::Leaving
                                    | DriverState::Complete
                            )
                            && d.assigned_charger == Some(id)
                            && op.charger == id
                            && op.phase == PlugPhase::Seated
                    })
                    .map(|(e, _, _)| e)
                    .ok_or("stale occupant")?;
                if allow {
                    w.get_mut::<OutletControl>(id).unwrap().permit = Some((entity, head));
                } else {
                    w.resource_scope(|w, mut site: Mut<StationSite>| {
                        let queue = &mut site.queue;
                        w.get_mut::<Driver>(entity).unwrap().dismiss(entity, queue);
                    });
                }
            }
            Stop { attempt, .. } => {
                if !c.is_charging || w.get::<Binding>(id).unwrap().attempt != attempt {
                    return Err("stale stop");
                }
                w.get_mut::<Charger>(id).unwrap().connectors.interrupted = true;
            }
            Jam { .. } => {
                if !c.is_charging {
                    return Err("no active charge");
                }
                w.get_mut::<Charger>(id).unwrap().connectors.jammed = true;
            }
            Fault { .. } => {
                if c.current_fault.is_some() || c.is_charging {
                    return Err("requires healthy idle station");
                }
                w.get_mut::<Charger>(id)
                    .unwrap()
                    .inject_fault(FaultType::GroundFault, tick as f32 / HZ as f32);
            }
        }
        Ok(())
    }
}
