//! The worker is a simulation entity. The renderer may attach visual
//! components to it, but neither walking nor work requires a sprite.
use super::*;
use crate::{grid::SiteGrid, site::BelongsToSite};
use bevy::ecs::system::SystemParam;
use bevy_northstar::prelude::*;

impl WalkToJob {
    pub fn spawn(self, commands: &mut Commands, on_foot: bool) -> Entity {
        let start = SiteGrid::grid_to_world(self.entry.0, self.entry.1);
        let mut worker = commands.spawn((
            Technician {
                target_charger: self.entity,
                phase: TechnicianPhase::WalkingToCharger,
                work_timer: 0.,
                target_bay: Some(self.bay),
            },
            TechnicianMovement::default(),
            AgentPos(UVec3::new(self.entry.0 as u32, self.entry.1 as u32, 0)),
            Transform::from_xyz(start.x, start.y, 15.),
            BelongsToSite::new(self.site),
            ChildOf(self.root),
        ));
        let id = worker.id();
        route_technician(worker.reborrow(), self.bay, on_foot);
        id
    }
}

#[derive(SystemParam)]
pub struct Crew<'w, 's> {
    workers: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Technician,
            &'static mut TechnicianMovement,
            &'static BelongsToSite,
            Option<&'static AgentPos>,
        ),
    >,
}
impl Crew<'_, '_> {
    pub fn ready(&self, a: Assignment) -> bool {
        self.workers
            .iter()
            .any(|(_, technician, movement, owner, at)| {
                owner.site_id == a.site
                    && technician.target_charger == a.entity
                    && technician.phase == TechnicianPhase::Working
                    && movement.phase == TechnicianPhase::Working
                    && match (technician.target_bay, at) {
                        (Some((x, y)), Some(pos)) => pos.0.x == x as u32 && pos.0.y == y as u32,
                        _ => true,
                    }
            })
    }

    pub fn redirect(
        &mut self,
        commands: &mut Commands,
        from: Assignment,
        next: NextStop,
        on_foot: bool,
    ) -> Option<Entity> {
        let (id, mut technician, mut movement, _, _) =
            self.workers.iter_mut().find(|(_, worker, _, owner, _)| {
                owner.site_id == from.site && worker.target_charger == from.entity
            })?;
        let (phase, target) = match next {
            NextStop::Offscreen => return None,
            NextStop::Charger { entity, bay } => {
                technician.target_charger = entity;
                technician.target_bay = Some(bay);
                (TechnicianPhase::WalkingToCharger, bay)
            }
            NextStop::Exit(exit) => (TechnicianPhase::WalkingToExit, exit),
        };
        technician.phase = phase;
        movement.phase = phase;
        route_technician(commands.entity(id), target, on_foot);
        Some(id)
    }
}

type AtRest = (
    Without<NextPos>,
    Without<Pathfind>,
    Without<Path>,
    Without<TechnicianWalk>,
);
type WorkerPosition = (
    Entity,
    &'static AgentPos,
    &'static mut Technician,
    &'static mut TechnicianMovement,
    &'static BelongsToSite,
);

#[derive(SystemParam)]
pub struct Arrivals<'w, 's> {
    workers: Query<'w, 's, WorkerPosition, AtRest>,
}

impl Arrivals<'_, '_> {
    pub fn update<R: LabourRate>(
        &mut self,
        commands: &mut Commands,
        tech: &mut TechnicianState,
        registry: &mut RepairRequestRegistry<R>,
        exit: impl Fn(SiteId) -> (i32, i32),
        mut working: impl FnMut(Entity),
    ) {
        for (id, pos, mut worker, mut movement, owner) in &mut self.workers {
            match worker.arrive(&mut movement, pos.0, exit(owner.site_id)) {
                Some(TechnicianPhase::Working)
                    if tech.active_charger() == Some(worker.target_charger)
                        && tech.destination_site_id() == Some(owner.site_id) =>
                {
                    if tech.begin_repairing()
                        && let Some(request) = tech.active_request_id()
                    {
                        registry.set_status(request, RepairRequestStatus::Repairing);
                    }
                    working(id);
                }
                Some(TechnicianPhase::Exited) => {
                    commands.entity(id).try_remove::<AgentPos>();
                }
                _ => {}
            }
        }
    }
}

/// Releasing an avatar does not authorize travel or buy parts. The
/// dispatch phase sees the idle technician later in the same frame.
pub fn cleanup_exited_technicians(
    mut commands: Commands,
    mut tech_state: ResMut<TechnicianState>,
    technicians: Query<(Entity, &TechnicianMovement), With<Technician>>,
) {
    for (entity, movement) in &technicians {
        if movement.phase == TechnicianPhase::Exited {
            commands.entity(entity).try_despawn();
            if tech_state.status() == TechStatus::LeavingSite {
                tech_state.set_idle();
            }
        }
    }
}

pub fn recover_orphaned_leaving_technician_system(
    mut tech_state: ResMut<TechnicianState>,
    technicians: Query<(), With<Technician>>,
) {
    if tech_state.status() == TechStatus::LeavingSite && technicians.is_empty() {
        tech_state.set_idle();
    }
}
