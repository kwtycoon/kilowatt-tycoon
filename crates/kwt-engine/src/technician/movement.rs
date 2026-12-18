//! Technician component and movement types
//!
//! Technicians use bevy_northstar for pathfinding, similar to vehicles.
//! The `TechnicianMovement` component tracks the current phase and speed,
//! while `AgentPos` and `Pathfind` handle the actual pathfinding.

#![allow(clippy::type_complexity)]
use crate::{driver::Driver, site::grid_to_world};
use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_northstar::prelude::*;
use std::collections::{HashMap, VecDeque};

/// Movement phase for technician animation
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default,
)]
pub enum TechnicianPhase {
    #[default]
    WalkingToCharger, // Walking from entry to charger
    Working,       // Performing repair at charger
    WalkingToExit, // Walking from charger to exit
    Exited,        // Off-screen, ready for cleanup
}

/// Technician entity component (spawned when on-site)
#[derive(Component, Debug, Clone)]
#[require(Visibility)]
pub struct Technician {
    /// Entity of the charger being repaired
    pub target_charger: Entity,
    /// Current phase of the repair job
    pub phase: TechnicianPhase,
    /// Animation timer for working animation (accumulates time in seconds)
    pub work_timer: f32,
    /// Target grid position for the charger (used for arrival detection)
    pub target_bay: Option<(i32, i32)>,
}

/// Technician movement component for smooth animations.
///
/// Pathfinding is handled by bevy_northstar's `AgentPos`, `Pathfind`, and `NextPos`.
/// This component tracks phase and speed for the movement system.
#[derive(serde::Serialize, serde::Deserialize, Component, Debug, Clone)]
pub struct TechnicianMovement {
    /// Current movement phase
    pub phase: TechnicianPhase,
    /// Movement speed (pixels per second)
    pub speed: f32,
}

impl Default for TechnicianMovement {
    fn default() -> Self {
        Self {
            phase: TechnicianPhase::WalkingToCharger,
            speed: 60.0, // Slower walking speed than vehicles
        }
    }
}
/// Destination reported to the shared arrival system once the avatar reaches
/// its physical work spot. A pedestrian never claims a vehicle's occupied cell.
#[derive(Component)]
pub struct TechnicianWalk(pub (i32, i32));

pub fn route_technician(
    mut avatar: bevy::ecs::system::EntityCommands,
    dest: (i32, i32),
    on_foot: bool,
) {
    if on_foot {
        avatar.try_insert(TechnicianWalk(dest));
    } else {
        avatar.try_insert(Pathfind::new_2d(dest.0 as u32, dest.1 as u32).mode(PathfindMode::AStar));
    }
}

impl Technician {
    /// Accept a logical arrival only at the destination for the current phase.
    pub fn arrive(
        &mut self,
        movement: &mut TechnicianMovement,
        at: UVec3,
        exit: (i32, i32),
    ) -> Option<TechnicianPhase> {
        use TechnicianPhase::*;
        let ((x, y), phase) = match movement.phase {
            WalkingToCharger => (self.target_bay?, Working),
            WalkingToExit => (exit, Exited),
            _ => return None,
        };
        if at.x != x as u32 || at.y != y as u32 {
            return None;
        }
        movement.phase = phase;
        self.phase = phase;
        Some(phase)
    }
}

/// Smooth travel between Northstar waypoints.
#[derive(SystemParam)]
pub struct Walkers<'w, 's> {
    commands: Commands<'w, 's>,
    time: Res<'w, Time>,
    query: Query<
        'w,
        's,
        (
            Entity,
            &'static mut AgentPos,
            &'static NextPos,
            &'static mut Transform,
            &'static TechnicianMovement,
        ),
        Without<TechnicianWalk>,
    >,
}
impl Walkers<'_, '_> {
    pub fn advance(mut self, speed_multiplier: f32) {
        for (entity, mut agent_pos, next_pos, mut transform, movement) in self.query.iter_mut() {
            // Calculate world position from grid position
            let target_world = grid_to_world(next_pos.0.x as i32, next_pos.0.y as i32);
            let current = transform.translation.truncate();

            // Use the technician's speed for smooth movement
            let speed = movement.speed * speed_multiplier;
            let step = speed * self.time.delta_secs();

            let distance = current.distance(target_world);

            if distance <= step || distance < 1.0 {
                // Arrived at next position
                transform.translation.x = target_world.x;
                transform.translation.y = target_world.y;

                // Update agent position to match
                agent_pos.0 = next_pos.0;

                // Remove NextPos to signal we're ready for the next step
                self.commands.entity(entity).try_remove::<NextPos>();
            } else {
                // Move towards target
                let direction = (target_world - current).normalize();
                transform.translation.x += direction.x * step;
                transform.translation.y += direction.y * step;
            }
        }
    }
}

/// Grid pedestrian approach. A vehicle retains its cell through the repair.
/// Report the logical bay only after reaching a walkable neighbour.
#[derive(SystemParam)]
pub struct Pedestrians<'w, 's> {
    commands: Commands<'w, 's>,
    time: Res<'w, Time>,
    crew: Query<
        'w,
        's,
        (
            Entity,
            &'static TechnicianWalk,
            &'static TechnicianMovement,
            &'static mut Transform,
            &'static mut AgentPos,
        ),
    >,
    cars: Query<'w, 's, &'static AgentPos, (With<Driver>, Without<TechnicianWalk>)>,
}
impl Pedestrians<'_, '_> {
    pub fn advance(mut self, walkable: impl Fn(IVec2) -> bool) {
        for (id, dest, motion, mut pose, mut pos) in &mut self.crew {
            let goal = ivec2(dest.0.0, dest.0.1);
            let start = pos.0.truncate().as_ivec2();
            let mut queue = VecDeque::from([start]);
            let mut parent = HashMap::from([(start, start)]);
            while let Some(cell) = queue.pop_front() {
                let at_work = motion.phase == TechnicianPhase::WalkingToCharger
                    && (cell - goal).abs().element_sum() == 1;
                if at_work || cell == goal {
                    if cell == start {
                        pos.0 = goal.as_uvec2().extend(0);
                        self.commands.entity(id).remove::<TechnicianWalk>();
                        break;
                    }
                    let mut next = cell;
                    while parent[&next] != start {
                        next = parent[&next];
                    }
                    let target = grid_to_world(next.x, next.y);
                    let xy = pose
                        .translation
                        .truncate()
                        .move_towards(target, motion.speed * self.time.delta_secs());
                    pose.translation = xy.extend(pose.translation.z);
                    if xy == target {
                        pos.0 = next.as_uvec2().extend(0);
                    }
                    break;
                }
                for delta in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                    let n = cell + delta;
                    if parent.contains_key(&n)
                        || !walkable(n)
                        || self.cars.iter().any(|c| c.0.truncate() == n.as_uvec2())
                    {
                        continue;
                    }
                    parent.insert(n, cell);
                    queue.push_back(n);
                }
            }
        }
    }
}
