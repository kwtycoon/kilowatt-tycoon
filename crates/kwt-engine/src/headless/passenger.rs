//! Physical handoff at passenger walking speed, without a rendered rig.
use crate::{
    charger::Charger,
    driver::Driver,
    handling::{ConnectorOperation, Handoff, PlugPhase, Timing},
};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(serde::Serialize, serde::Deserialize, Clone, Component, Default)]
pub struct Binding {
    pub attempt: u64,
    pub expires: Option<u64>,
}

#[derive(SystemParam)]
pub struct Passengers<'w, 's, O: Send + Sync + 'static> {
    commands: Commands<'w, 's>,
    drivers: Query<
        'w,
        's,
        (
            Entity,
            &'static Driver,
            &'static mut ConnectorOperation,
            Option<&'static mut Handoff>,
        ),
    >,
    chargers: Query<'w, 's, (&'static mut Charger<O>, &'static mut Binding)>,
}

impl<O: Send + Sync + 'static> Passengers<'_, '_, O> {
    pub fn advance(mut self, now: f32, delta: f32, maintenance: f32) {
        for (id, d, mut op, handoff) in &mut self.drivers {
            let Ok((mut unit, mut binding)) = self.chargers.get_mut(op.charger) else {
                self.commands
                    .entity(id)
                    .remove::<(ConnectorOperation, Handoff)>();
                continue;
            };
            let Some(mut action) = handoff else {
                binding.attempt += 1;
                // Passenger fixture. At human pace the driver walks to the
                // cabinet and carries the lead to the vehicle inlet.
                self.commands
                    .entity(id)
                    .insert(Handoff::new(Timing::new(2.25, 2., 1.5)));
                continue;
            };
            let release = op.should_release(d, &mut action.powered, unit.accepts_token());
            if op.phase == PlugPhase::Stuck {
                unit.retry_release(delta, now);
            }
            if release {
                unit.report_stuck_connector(now);
            }
            let was = op.phase;
            let finished = action.advance(&mut op.phase, delta, release, unit.connectors.jammed);
            if was != op.phase && op.phase == PlugPhase::Seated {
                if let Some(head) = unit.head_for(d.port()) {
                    unit.mate_connector(head, maintenance);
                } else {
                    op.phase = PlugPhase::Returning;
                }
            }
            if op.phase == PlugPhase::Returning && action.cursor <= action.timing.align {
                unit.release_connector(now);
            }
            if finished {
                self.commands
                    .entity(id)
                    .remove::<(ConnectorOperation, Handoff)>();
            }
        }
    }
}
