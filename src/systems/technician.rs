//! Technician dispatch and repair systems
//!
//! The flat game uses Northstar. A live 3D site supplies a pedestrian route
//! so technicians can walk up to a cabinet beside an occupied parking bay.

use bevy::prelude::*;
use bevy_northstar::prelude::*;

use crate::components::charger::Charger;
use crate::components::emotion::{TechnicianEmotion, TechnicianEmotionReason};
use crate::components::technician::{Technician, TechnicianMovement, TechnicianPhase};
use crate::components::{BelongsToSite, ConnectorOperation, FaultType, PlugPhase};
use crate::events::{
    ChargerFaultEvent, ChargerFaultResolvedEvent, RepairCompleteEvent, RepairFailedEvent,
    SiteSoldEvent, TechnicianDispatchEvent,
};
use crate::resources::{
    BASE_TRAVEL_TIME, GameClock, GameState, MultiSiteManager, QueuedDispatch, RepairRequestId,
    RepairRequestRegistry, RepairRequestSource, RepairRequestStatus, RepairResolution,
    SelectedChargerEntity, SiteGrid, SiteId, TechStatus, TechnicianRate, TechnicianState,
    calculate_travel_time,
};
use rand::Rng;

mod cleanup;
mod dispatch;
mod hero;

pub use cleanup::{
    cleanup_exited_technicians, cleanup_sold_charger_references,
    cleanup_sold_site_technician_state, cleanup_technicians_on_day_end,
    recover_orphaned_leaving_technician_system,
};
pub use dispatch::{
    dispatch_closing_assistance, dispatch_technician_system, om_auto_dispatch_system,
    reconcile_repair_requests_system, recover_dispatchable_requests_system, start_next_queued_job,
};
pub use hero::{CompletedRepairs, hero_repair_system};
pub(crate) use hero::{labour_bill, parts_bill};

/// Only a trapped driver *asking* for help admits an on-site worker during
/// handling. Even a second fault on the very same head has to wait until it
/// is back on the rack. Never start the clock during the driver's own tries.
fn customer_blocks_phase(charger: &Charger, phase: Option<PlugPhase>) -> bool {
    if charger.is_charging {
        return true;
    }
    if charger.current_fault == Some(FaultType::StuckConnector) {
        return !charger.connectors.jammed
            || charger.connectors.engaged.is_none()
            || phase != Some(PlugPhase::Stuck);
    }
    charger.connectors.engaged.is_some() || phase.is_some()
}

/// Get a random technician failure message for family-friendly frustration
fn get_failure_message() -> String {
    let messages = [
        "Don't have the right parts for this one...",
        "Diagnostics aren't giving me what I need here.",
        "Need more detailed schematics to fix this properly.",
        "This requires specialized equipment I don't have on the truck.",
    ];
    let mut rng = rand::rng();
    let index = rng.random_range(0..messages.len());
    messages[index].to_string()
}

fn resolve_technician_target_bay(grid: &SiteGrid, grid_pos: (i32, i32)) -> (i32, i32) {
    grid.get_tile(grid_pos.0, grid_pos.1)
        .and_then(|tile| tile.linked_parking_bay)
        .unwrap_or(grid_pos)
}

fn is_viewed_site_active_job(tech_state: &TechnicianState, multi_site: &MultiSiteManager) -> bool {
    tech_state.active_site_id().is_some()
        && tech_state.active_site_id() == multi_site.viewed_site_id
}

fn needs_release(registry: &RepairRequestRegistry, request: RepairRequestId) -> bool {
    registry
        .get(request)
        .is_some_and(|r| r.status.is_open() && r.fault_type == Some(FaultType::StuckConnector))
}

fn next_release(tech: &TechnicianState, registry: &RepairRequestRegistry) -> Option<usize> {
    tech.dispatch_queue
        .iter()
        .position(|job| needs_release(registry, job.request_id))
}

fn hired(registry: &RepairRequestRegistry, id: RepairRequestId) -> bool {
    registry
        .get(id)
        .is_some_and(|r| r.status.is_open() && r.service.is_some())
}

/// A paid visit or trapped driver keeps moving, even on a hidden site.
/// Also finish an in-progress job that would block one in the queue.
/// The 3D pedestrian map is independent of the camera and road grid.
fn can_reach_job(
    tech: &TechnicianState,
    sites: &MultiSiteManager,
    registry: &RepairRequestRegistry,
    on_foot: bool,
) -> bool {
    is_viewed_site_active_job(tech, sites)
        || (on_foot
            && (tech
                .active_request_id()
                .is_some_and(|id| needs_release(registry, id) || hired(registry, id))
                || tech.dispatch_queue.iter().any(|q| {
                    needs_release(registry, q.request_id) || hired(registry, q.request_id)
                })))
}

fn reprioritize_viewed_site_work(
    tech_state: &mut TechnicianState,
    chargers: &Query<(&Charger, &BelongsToSite)>,
    multi_site: &MultiSiteManager,
    repair_requests: &mut RepairRequestRegistry,
) {
    let Some(viewed_site_id) = multi_site.viewed_site_id else {
        return;
    };
    if !tech_state.has_queued_dispatch_for_site(viewed_site_id) {
        return;
    }
    if !matches!(
        tech_state.status(),
        TechStatus::EnRoute | TechStatus::WaitingAtSite
    ) {
        return;
    }

    let Some(active_site_id) = tech_state.active_site_id() else {
        return;
    };
    if active_site_id == viewed_site_id {
        return;
    }

    let Some(request_id) = tech_state.active_request_id() else {
        return;
    };
    let Some(charger_entity) = tech_state.active_charger() else {
        return;
    };
    let Ok((charger, belongs)) = chargers.get(charger_entity) else {
        return;
    };

    if needs_release(repair_requests, request_id) || hired(repair_requests, request_id) {
        return;
    }
    if !repair_requests.set_status(request_id, RepairRequestStatus::Queued) {
        warn!(
            "Unable to reprioritize offscreen technician work for request {:?}",
            request_id
        );
        return;
    }

    let charger_id = charger.id.clone();
    tech_state.set_idle();
    let _ = tech_state.queue_dispatch_front(
        request_id,
        charger_entity,
        charger_id.clone(),
        belongs.site_id,
    );
    info!(
        "Visible site {:?} reprioritized technician work ahead of offscreen request {:?} on site {:?} ({})",
        viewed_site_id, request_id, belongs.site_id, charger_id
    );
}

fn despawn_technician_avatar(
    commands: &mut Commands,
    technicians: &Query<(Entity, &Technician, &BelongsToSite)>,
) {
    for (entity, _, _) in technicians.iter() {
        commands.entity(entity).try_despawn();
    }
}

/// Destination reported to the shared arrival system once the avatar reaches
/// its physical work spot. A pedestrian never claims a vehicle's occupied cell.
#[derive(Component)]
pub struct TechnicianWalk(pub (i32, i32));

fn route_technician(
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

fn spawn_walking_avatar(
    commands: &mut Commands,
    tech_state: &TechnicianState,
    multi_site: &MultiSiteManager,
    chargers: &Query<(&Charger, &Transform, &BelongsToSite)>,
    game_clock: &GameClock,
    technicians: &Query<(Entity, &Technician, &BelongsToSite)>,
    on_foot: bool,
) {
    if !matches!(
        tech_state.status(),
        TechStatus::WaitingAtSite | TechStatus::WalkingOnSite | TechStatus::Repairing
    ) {
        return;
    }

    if !technicians.is_empty() {
        return;
    }

    let Some(charger_entity) = tech_state.active_charger() else {
        return;
    };
    let Some(site_id) = tech_state.destination_site_id() else {
        return;
    };
    let Some(site) = multi_site.get_site(site_id) else {
        return;
    };
    let Some(site_root_entity) = site.root_entity else {
        return;
    };
    let Ok((charger, charger_transform, belongs)) = chargers.get(charger_entity) else {
        return;
    };

    let target_bay = if let Some(bay_pos) = charger.grid_position {
        resolve_technician_target_bay(&site.grid, bay_pos)
    } else {
        let charger_world = Vec2::new(
            charger_transform.translation.x - site.world_offset().x,
            charger_transform.translation.y - site.world_offset().y,
        );
        resolve_technician_target_bay(&site.grid, SiteGrid::world_to_grid(charger_world))
    };
    spawn_technician(
        commands,
        game_clock,
        site_root_entity,
        *belongs,
        charger_entity,
        site.grid.entry_pos,
        target_bay,
        on_foot,
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_technician(
    commands: &mut Commands,
    game_clock: &GameClock,
    site_root_entity: Entity,
    belongs: BelongsToSite,
    charger_entity: Entity,
    entry_pos: (i32, i32),
    target_bay: (i32, i32),
    on_foot: bool,
) {
    let start_world = SiteGrid::grid_to_world(entry_pos.0, entry_pos.1);

    commands.entity(site_root_entity).with_children(|parent| {
        let avatar = parent.spawn((
            Technician {
                target_charger: charger_entity,
                phase: TechnicianPhase::WalkingToCharger,
                work_timer: 0.0,
                target_bay: Some(target_bay),
            },
            TechnicianMovement {
                phase: TechnicianPhase::WalkingToCharger,
                speed: 60.0,
            },
            AgentPos(UVec3::new(entry_pos.0 as u32, entry_pos.1 as u32, 0)),
            Transform::from_xyz(start_world.x, start_world.y, 15.0),
            GlobalTransform::default(),
            belongs,
            TechnicianEmotion::new(
                TechnicianEmotionReason::ArrivingAtSite,
                game_clock.total_real_time,
            ),
        ));
        route_technician(avatar, target_bay, on_foot);
    });
}

fn technician_is_visibly_ready_to_repair(
    tech_state: &TechnicianState,
    technicians: &mut Query<(
        Entity,
        &mut Technician,
        &mut TechnicianMovement,
        &mut TechnicianEmotion,
        &BelongsToSite,
        Option<&AgentPos>,
    )>,
) -> bool {
    let Some(site_id) = tech_state.destination_site_id() else {
        return false;
    };
    let Some(charger_entity) = tech_state.active_charger() else {
        return false;
    };

    technicians.iter_mut().any(
        |(_entity, technician, movement, _emotion, belongs, agent_pos)| {
            if belongs.site_id != site_id
                || technician.target_charger != charger_entity
                || technician.phase != TechnicianPhase::Working
                || movement.phase != TechnicianPhase::Working
            {
                return false;
            }

            match (technician.target_bay, agent_pos) {
                (Some((bay_x, bay_y)), Some(agent_pos)) => {
                    agent_pos.0.x == bay_x as u32 && agent_pos.0.y == bay_y as u32
                }
                _ => true,
            }
        },
    )
}

enum ActiveJobValidation {
    Valid {
        request_id: RepairRequestId,
        charger_entity: Entity,
        site_id: SiteId,
    },
    Invalid {
        request_id: Option<RepairRequestId>,
        resolution: Option<RepairResolution>,
        reason: &'static str,
    },
}

fn validate_active_job(
    tech_state: &TechnicianState,
    chargers: &Query<(&Charger, &BelongsToSite)>,
    repair_requests: &RepairRequestRegistry,
) -> ActiveJobValidation {
    let Some(request_id) = tech_state.active_request_id() else {
        return ActiveJobValidation::Invalid {
            request_id: None,
            resolution: None,
            reason: "active technician job has no repair request",
        };
    };
    let Some(charger_entity) = tech_state.active_charger() else {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician job has no charger target",
        };
    };
    let Some(site_id) = tech_state.destination_site_id() else {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician job has no destination site",
        };
    };

    let Some(request) = repair_requests.get(request_id) else {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician job lost its repair request",
        };
    };

    if !request.status.is_open() {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician job references a terminal request",
        };
    }

    if request.charger_entity != charger_entity || request.site_id != site_id {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician job no longer matches its repair request",
        };
    }

    let Ok((charger, belongs)) = chargers.get(charger_entity) else {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: Some(RepairResolution::Cancelled),
            reason: "active technician charger no longer exists",
        };
    };

    if belongs.site_id != site_id {
        return ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: None,
            reason: "active technician charger moved to a different site",
        };
    }

    if let Some(service) = request.service {
        return if service.matches(request, charger, site_id) {
            ActiveJobValidation::Valid {
                request_id,
                charger_entity,
                site_id,
            }
        } else {
            ActiveJobValidation::Invalid {
                request_id: Some(request_id),
                resolution: Some(RepairResolution::Cancelled),
                reason: "the commissioned cabinet or fault changed",
            }
        };
    }

    match charger.current_fault {
        None => ActiveJobValidation::Invalid {
            request_id: Some(request_id),
            resolution: Some(RepairResolution::Resolved),
            reason: "active technician charger fault already cleared",
        },
        Some(fault_type)
            if !fault_type.requires_technician() || !request.matches_charger(charger, site_id) =>
        {
            ActiveJobValidation::Invalid {
                request_id: Some(request_id),
                resolution: Some(RepairResolution::Cancelled),
                reason: "active technician job no longer matches the approved fault",
            }
        }
        Some(_) => ActiveJobValidation::Valid {
            request_id,
            charger_entity,
            site_id,
        },
    }
}

fn abort_invalid_active_job(
    tech_state: &mut TechnicianState,
    chargers: &mut Query<(&mut Charger, &BelongsToSite)>,
    multi_site: &MultiSiteManager,
    game_state: &mut GameState,
    profile: &crate::resources::PlayerProfile,
    repair_requests: &mut RepairRequestRegistry,
    game_clock: &GameClock,
    reason: &'static str,
    request_id: Option<RepairRequestId>,
    resolution: Option<RepairResolution>,
) {
    warn!("Aborting technician job: {reason}");
    if let (Some(request_id), Some(resolution)) = (request_id, resolution) {
        let _ = repair_requests.resolve(request_id, game_clock.total_game_time, resolution);
    }
    tech_state.set_idle();
    start_next_queued_job(
        tech_state,
        chargers,
        multi_site,
        game_state,
        profile,
        repair_requests,
        game_clock,
    );
}

/// Computed values returned by `start_job` for use by the caller.
struct JobResult {
    charger_id: String,
    repair_duration: f32,
    dispatch_cost: f32,
}

/// Total seconds of work used by both dispatch and the station's repair display.
pub fn repair_duration(
    fault_type: crate::components::FaultType,
    site: Option<&crate::resources::SiteState>,
    profile: &crate::resources::PlayerProfile,
) -> f32 {
    work_duration(fault_type.repair_duration_secs(), site, profile)
}

pub(crate) fn work_duration(
    base_repair: f32,
    site: Option<&crate::resources::SiteState>,
    profile: &crate::resources::PlayerProfile,
) -> f32 {
    let downtime_mult = match profile.active_perk() {
        Some(crate::resources::CharacterPerk::EfficiencyFreak {
            downtime_multiplier,
        }) => downtime_multiplier,
        _ => 1.0,
    };
    base_repair * downtime_mult * site.map_or(1.0, |s| s.site_upgrades.repair_time_multiplier())
}

/// Quoting and dispatch use the same travel model. Only the first
/// visit at a property includes the trip there.
pub(crate) fn travel_seconds(
    origin: Option<SiteId>,
    destination: SiteId,
    sites: &MultiSiteManager,
) -> f32 {
    let Some(origin) = origin else {
        return BASE_TRAVEL_TIME;
    };
    if origin == destination {
        return 0.;
    }
    let archetype = |id| {
        sites
            .get_site(id)
            .map_or(crate::resources::SiteArchetype::ParkingLot, |s| s.archetype)
    };
    calculate_travel_time(archetype(origin), archetype(destination))
}

#[derive(Clone, Copy)]
enum Job {
    Fault(FaultType),
    Service(f32),
}

fn queued_job(
    dispatch: &QueuedDispatch,
    c: &Charger,
    site: SiteId,
    registry: &RepairRequestRegistry,
) -> Option<Job> {
    let r = registry.get(dispatch.request_id)?;
    if !r.status.is_open()
        || r.charger_entity != dispatch.charger_entity
        || dispatch.site_id != site
        || dispatch.charger_id != c.id
        || !r.matches_charger(c, site)
    {
        return None;
    }
    if let Some(call) = r.service {
        return call
            .matches(r, c, site)
            .then_some(Job::Service(call.work_seconds));
    }
    c.current_fault
        .filter(FaultType::requires_technician)
        .map(Job::Fault)
}

/// Shared by travel and on-site chaining. An accepted service quote
/// posts at completion, regular fault dispatch still buys parts up front.
fn start_job(
    game_state: &mut GameState,
    profile: &crate::resources::PlayerProfile,
    dispatch: &QueuedDispatch,
    job: Job,
    charger: &mut Charger,
    sites: &MultiSiteManager,
    registry: &mut RepairRequestRegistry,
) -> JobResult {
    let fault_type = match job {
        Job::Fault(fault) => fault,
        Job::Service(repair_duration) => {
            return JobResult {
                charger_id: dispatch.charger_id.clone(),
                repair_duration,
                dispatch_cost: 0.,
            };
        }
    };
    let bill_dispatch_costs = registry.mark_dispatch_costs_recorded(dispatch.request_id);
    // A new job can be on another site even when the player is still looking
    // at the last one. O&M only reduces work at the cabinet, never the trip.
    let site = sites.get_site(dispatch.site_id);
    let warranty_tier = site
        .map(|s| s.service_strategy.warranty_tier)
        .unwrap_or_default();
    let repair_duration = repair_duration(fault_type, site, profile);
    let dispatch_cost = if bill_dispatch_costs {
        let cost = hero::field_parts(game_state, charger, fault_type, warranty_tier);
        game_state.record_dispatch();
        cost
    } else {
        0.
    };
    JobResult {
        charger_id: dispatch.charger_id.clone(),
        repair_duration,
        dispatch_cost,
    }
}

fn recover_from_travel_abort(
    tech_state: &mut TechnicianState,
    chargers: &mut Query<(&mut Charger, &BelongsToSite)>,
    multi_site: &MultiSiteManager,
    game_state: &mut GameState,
    profile: &crate::resources::PlayerProfile,
    repair_requests: &mut RepairRequestRegistry,
    game_clock: &GameClock,
) {
    if let Some(request_id) = tech_state.active_request_id() {
        let _ = repair_requests.set_status(request_id, RepairRequestStatus::NeedsRetry);
    }
    tech_state.set_idle();

    start_next_queued_job(
        tech_state,
        chargers,
        multi_site,
        game_state,
        profile,
        repair_requests,
        game_clock,
    );
}

/// Update technician travel timer and spawn entity when arriving at site
pub fn technician_travel_system(
    mut commands: Commands,
    mut tech_state: ResMut<TechnicianState>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    multi_site: Res<MultiSiteManager>,
    transforms: Query<&Transform>,
    mut dispatch_chargers: Query<(&mut Charger, &BelongsToSite)>,
    mut game_state: ResMut<GameState>,
    profile: Res<crate::resources::PlayerProfile>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    approach: Option<Res<crate::resources::TechnicianApproach>>,
) {
    if game_clock.is_paused() || tech_state.status() != TechStatus::EnRoute {
        return;
    }

    match validate_active_job(
        &tech_state,
        &dispatch_chargers.as_readonly(),
        &repair_requests,
    ) {
        ActiveJobValidation::Valid { .. } => {}
        ActiveJobValidation::Invalid {
            request_id,
            resolution,
            reason,
        } => {
            abort_invalid_active_job(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
                reason,
                request_id,
                resolution,
            );
            return;
        }
    }

    let delta = time.delta_secs() * game_clock.speed.multiplier();
    tech_state.job_time_elapsed +=
        delta.min(tech_state.travel_remaining().unwrap_or_default().max(0.));
    let travel_remaining = tech_state.tick_travel(delta).unwrap_or(0.0);

    if travel_remaining <= 0.0 {
        // Arrived at site, spawn technician entity and start walking to charger
        let Some(charger_entity) = tech_state.active_charger() else {
            warn!("Technician arrived but no target charger set");
            recover_from_travel_abort(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
            );
            return;
        };

        let (Ok((charger, belongs)), Ok(charger_transform)) = (
            dispatch_chargers.get(charger_entity),
            transforms.get(charger_entity),
        ) else {
            warn!("Technician arrived but target charger not found");
            recover_from_travel_abort(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
            );
            return;
        };

        // Get the charger's grid position
        let charger_bay = charger.grid_position;

        // Get the site to determine entry point and pathfinding
        let Some(site_id) = tech_state.destination_site_id() else {
            warn!("Technician arrived but no destination site set");
            recover_from_travel_abort(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
            );
            return;
        };

        let Some(site) = multi_site.get_site(site_id) else {
            warn!("Technician arrived but site not found");
            recover_from_travel_abort(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
            );
            return;
        };

        // Determine target position for pathfinding
        let target_bay = if let Some(bay_pos) = charger_bay {
            resolve_technician_target_bay(&site.grid, bay_pos)
        } else {
            // Fallback: convert charger world position to grid
            let charger_world = Vec2::new(
                charger_transform.translation.x - site.world_offset().x,
                charger_transform.translation.y - site.world_offset().y,
            );
            resolve_technician_target_bay(&site.grid, SiteGrid::world_to_grid(charger_world))
        };

        if !can_reach_job(
            &tech_state,
            &multi_site,
            &repair_requests,
            approach.is_some(),
        ) {
            tech_state.complete_job_at(site_id);
            let _ = tech_state.begin_waiting_at_site();
            if let Some(request_id) = tech_state.active_request_id() {
                let _ = repair_requests.set_status(request_id, RepairRequestStatus::WaitingAtSite);
            }
            info!(
                "Technician arrived at offscreen site {:?}, waiting to visibly continue repair on {}",
                site_id, charger.id
            );
            return;
        }

        if let Some(site_root_entity) = site.root_entity {
            spawn_technician(
                &mut commands,
                &game_clock,
                site_root_entity,
                *belongs,
                charger_entity,
                site.grid.entry_pos,
                target_bay,
                approach.is_some(),
            );

            // Transition to WalkingOnSite to prevent spawning duplicate entities
            tech_state.begin_walking_on_site();
            if let Some(request_id) = tech_state.active_request_id() {
                let _ = repair_requests.set_status(request_id, RepairRequestStatus::WalkingOnSite);
            }

            info!(
                "Technician arrived at site {:?}, pathfinding to charger {} at ({}, {})",
                site_id, charger.id, target_bay.0, target_bay.1
            );
        } else {
            warn!("Site root entity not found for technician spawn");
            recover_from_travel_abort(
                &mut tech_state,
                &mut dispatch_chargers,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
            );
        }
    }
}

pub fn sync_viewed_technician_avatar_system(
    mut commands: Commands,
    mut tech_state: ResMut<TechnicianState>,
    game_clock: Res<GameClock>,
    multi_site: Res<MultiSiteManager>,
    chargers: Query<(&Charger, &Transform, &BelongsToSite)>,
    technicians: Query<(Entity, &Technician, &BelongsToSite)>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    approach: Option<Res<crate::resources::TechnicianApproach>>,
) {
    if tech_state.status() == TechStatus::Idle || tech_state.status() == TechStatus::EnRoute {
        if !technicians.is_empty() {
            despawn_technician_avatar(&mut commands, &technicians);
        }
        return;
    }

    if !can_reach_job(
        &tech_state,
        &multi_site,
        &repair_requests,
        approach.is_some(),
    ) {
        if !technicians.is_empty() {
            despawn_technician_avatar(&mut commands, &technicians);
        }
        return;
    }

    if tech_state.status() == TechStatus::WaitingAtSite {
        let _ = tech_state.begin_walking_on_site();
        if let Some(request_id) = tech_state.active_request_id() {
            let _ = repair_requests.set_status(request_id, RepairRequestStatus::WalkingOnSite);
        }
    }

    spawn_walking_avatar(
        &mut commands,
        &tech_state,
        &multi_site,
        &chargers,
        &game_clock,
        &technicians,
        approach.is_some(),
    );
}

/// Move technicians smoothly toward their NextPos (bevy_northstar pathfinding).
///
/// This is the technician equivalent of `northstar_move_vehicles`.
pub fn technician_movement_system(
    mut commands: Commands,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    build_state: Res<crate::resources::BuildState>,
    mut query: Query<
        (
            Entity,
            &mut AgentPos,
            &NextPos,
            &mut Transform,
            &TechnicianMovement,
        ),
        Without<TechnicianWalk>,
    >,
) {
    if game_clock.is_paused() || !build_state.is_open {
        return;
    }

    let speed_multiplier = game_clock.speed.visual_multiplier();

    for (entity, mut agent_pos, next_pos, mut transform, movement) in query.iter_mut() {
        // Calculate world position from grid position
        let target_world = SiteGrid::grid_to_world(next_pos.0.x as i32, next_pos.0.y as i32);
        let current = transform.translation.truncate();

        // Use the technician's speed for smooth movement
        let speed = movement.speed * speed_multiplier;
        let step = speed * time.delta_secs();

        let distance = current.distance(target_world);

        if distance <= step || distance < 1.0 {
            // Arrived at next position
            transform.translation.x = target_world.x;
            transform.translation.y = target_world.y;

            // Update agent position to match
            agent_pos.0 = next_pos.0;

            // Remove NextPos to signal we're ready for the next step
            commands.entity(entity).try_remove::<NextPos>();
        } else {
            // Move towards target
            let direction = (target_world - current).normalize();
            transform.translation.x += direction.x * step;
            transform.translation.y += direction.y * step;
        }
    }
}

/// Detect when technicians have reached their destination.
///
/// When a technician reaches their target (no more path), transition their phase.
pub fn technician_arrival_detection(
    mut commands: Commands,
    mut tech_state: ResMut<TechnicianState>,
    game_clock: Res<GameClock>,
    build_state: Res<crate::resources::BuildState>,
    multi_site: Res<MultiSiteManager>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    mut query: Query<
        (
            Entity,
            &AgentPos,
            &mut Technician,
            &mut TechnicianMovement,
            &mut TechnicianEmotion,
            &BelongsToSite,
        ),
        (
            Without<NextPos>,
            Without<Pathfind>,
            Without<Path>,
            Without<TechnicianWalk>,
        ),
    >,
) {
    if !build_state.is_open {
        return;
    }

    for (entity, agent_pos, mut technician, mut movement, mut emotion, belongs) in query.iter_mut()
    {
        match movement.phase {
            TechnicianPhase::WalkingToCharger => {
                // Check if we've reached the target bay
                if let Some((bay_x, bay_y)) = technician.target_bay {
                    let at_bay = agent_pos.0.x == bay_x as u32 && agent_pos.0.y == bay_y as u32;
                    if at_bay {
                        movement.phase = TechnicianPhase::Working;
                        technician.phase = TechnicianPhase::Working;
                        tech_state.begin_repairing();
                        if let Some(request_id) = tech_state.active_request_id() {
                            let _ = repair_requests
                                .set_status(request_id, RepairRequestStatus::Repairing);
                        }
                        emotion.set_reason(
                            TechnicianEmotionReason::StartingRepair,
                            game_clock.total_real_time,
                        );
                        info!("Technician arrived at charger, starting repair");
                    }
                }
            }
            TechnicianPhase::WalkingToExit => {
                // Check if we've reached the exit position for this site
                let exit_pos = multi_site
                    .get_site(belongs.site_id)
                    .map(|site| site.grid.exit_pos)
                    .unwrap_or((15, 11));

                let at_exit =
                    agent_pos.0.x == exit_pos.0 as u32 && agent_pos.0.y == exit_pos.1 as u32;

                if at_exit {
                    movement.phase = TechnicianPhase::Exited;
                    technician.phase = TechnicianPhase::Exited;
                    // Remove pathfinding components
                    commands.entity(entity).try_remove::<AgentPos>();
                    info!("Technician reached exit");
                }
            }
            _ => {}
        }
    }
}

/// Update technician repair timer and complete repairs
pub fn technician_repair_system(
    mut commands: Commands,
    mut tech_state: ResMut<TechnicianState>,
    mut charger_queries: ParamSet<(
        Query<(&mut Charger, &GlobalTransform, &BelongsToSite)>,
        Query<(&mut Charger, &BelongsToSite)>,
        Query<(Entity, &ConnectorOperation)>,
    )>,
    mut technicians: Query<(
        Entity,
        &mut Technician,
        &mut TechnicianMovement,
        &mut TechnicianEmotion,
        &BelongsToSite,
        Option<&AgentPos>,
    )>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    multi_site: Res<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    profile: Res<crate::resources::PlayerProfile>,
    mut completion: CompletedRepairs,
    mut repair_failed_events: MessageWriter<RepairFailedEvent>,
    (approach, contact, mut scripted): (
        Option<Res<crate::resources::TechnicianApproach>>,
        Option<Res<crate::resources::ServiceContact>>,
        Option<ResMut<super::ScriptRandom>>,
    ),
    mut dispatch_events: MessageWriter<TechnicianDispatchEvent>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    image_assets: Res<crate::resources::ImageAssets>,
    images: Res<Assets<Image>>,
) {
    if game_clock.is_paused() || tech_state.status() != TechStatus::Repairing {
        return;
    }

    let mut charger_query = charger_queries.p1();
    match validate_active_job(&tech_state, &charger_query.as_readonly(), &repair_requests) {
        ActiveJobValidation::Valid {
            request_id,
            charger_entity,
            site_id,
        } => {
            let _ = (request_id, site_id);
            if charger_query
                .get(charger_entity)
                .is_ok_and(|(c, _)| c.connectors.service)
            {
                return;
            }
        }
        ActiveJobValidation::Invalid {
            request_id,
            resolution,
            reason,
        } => {
            abort_invalid_active_job(
                &mut tech_state,
                &mut charger_query,
                &multi_site,
                &mut game_state,
                &profile,
                &mut repair_requests,
                &game_clock,
                reason,
                request_id,
                resolution,
            );
            return;
        }
    }

    if approach
        .as_ref()
        .and_then(|a| a.0)
        .is_some_and(|id| Some(id) == tech_state.active_charger())
        || !can_reach_job(
            &tech_state,
            &multi_site,
            &repair_requests,
            approach.is_some(),
        )
        || !technician_is_visibly_ready_to_repair(&tech_state, &mut technicians)
    {
        return;
    }

    let Some(id) = tech_state.active_charger() else {
        return;
    };
    let visit = charger_queries
        .p2()
        .iter()
        .find(|(_, op)| op.charger == id)
        .map(|(driver, op)| (driver, op.phase));
    let read = charger_queries.p1();
    let Ok((unit, owner)) = read.get(id) else {
        return;
    };
    if customer_blocks_phase(unit, visit.map(|(_, phase)| phase)) {
        return;
    }

    let releasing = unit.current_fault == Some(FaultType::StuckConnector);
    if releasing
        && let Some((driver, _)) = visit
        && contact
            .as_ref()
            .is_some_and(|a| !a.permits(owner.site_id, id, driver, true))
    {
        return;
    }
    let callout = tech_state
        .active_request_id()
        .filter(|&req| hired(&repair_requests, req));
    // Keep hands-on work visible at station speed. If the host is in
    // Garage elsewhere, respect the real-time clock there too.
    let mut rate = game_clock.speed.multiplier();
    if releasing || callout.is_some() {
        rate = rate.min(240. * game_clock.speed.drama_multiplier());
    }
    let delta = time.delta_secs() * rate;
    // A posted hero is an observer. Only the technician's actual time
    // advances this repair, with the agreed rate applied on completion.
    let remaining = tech_state.repair_remaining().unwrap_or_default().max(0.);
    let work = delta.min(remaining);
    tech_state.job_time_elapsed += work;
    let repair_remaining = tech_state.tick_repair(work).unwrap_or(0.0);

    if repair_remaining <= 0.0 {
        // Repair attempt complete
        let Some(charger_entity) = tech_state.active_charger() else {
            warn!("Technician finished repair but no target charger set");
            tech_state.set_idle();
            return;
        };
        let active_request_id = tech_state.active_request_id();

        let mut charger_query = charger_queries.p0();
        let Ok((mut charger, global_transform, belongs)) = charger_query.get_mut(charger_entity)
        else {
            warn!(
                "Technician finished repair but target charger {:?} not found",
                charger_entity
            );
            if let Some(request_id) = active_request_id {
                let _ = repair_requests.resolve(
                    request_id,
                    game_clock.total_game_time,
                    RepairResolution::Cancelled,
                );
            }
            tech_state.set_idle();
            return;
        };
        let completed_site_id = tech_state.destination_site_id().unwrap_or(belongs.site_id);

        // Calculate labor cost (travel + repair time at hourly rate)
        let rate = active_request_id
            .and_then(|id| repair_requests.get(id))
            .and_then(|r| r.service.map(|c| c.rate).or(r.field_rate))
            .unwrap_or_default();
        let base_labour = tech_state.calculate_job_cost();
        let labor_cost = base_labour * rate.multiplier();

        // Capture fault info before potentially clearing
        let occurred_at = charger
            .fault_occurred_at
            .unwrap_or(game_clock.total_game_time);
        let resolved_at = game_clock.total_game_time;
        let downtime = resolved_at - occurred_at;
        let charger_id = charger.id.clone();
        let repair_cost = if let Some(request) = callout.and_then(|id| repair_requests.get_mut(id))
            && let Some(service) = &mut request.service
        {
            let paid = service.finish(
                &mut charger,
                &mut game_state,
                base_labour,
                request.dispatch_costs_recorded,
            );
            request.dispatch_costs_recorded = true;
            paid
        } else {
            let warranty = multi_site
                .get_site(belongs.site_id)
                .map(|s| s.service_strategy.warranty_tier)
                .unwrap_or_default();
            let theft = charger.current_fault == Some(FaultType::CableTheft);
            let paid = labour_bill(&mut game_state, theft, labor_cost, warranty);
            charger.total_repair_opex += paid;
            paid
        };

        let failure_chance = multi_site
            .get_site(belongs.site_id)
            .map(|s| s.service_strategy.repair_failure_chance())
            .unwrap_or(0.20);

        let mut rng = rand::rng();
        // The Garage quote covers a completed job. Ordinary fault
        // dispatch retains the service strategy's failure and retry rules.
        let repair_failed = callout.is_none()
            && !releasing
            && scripted
                .as_mut()
                .map_or_else(|| rng.random::<f32>(), |r| r.0.random::<f32>())
                < failure_chance;

        if repair_failed {
            // Repair failed - charger stays broken (fault remains on charger)
            let failure_reason = get_failure_message();

            info!(
                "Repair FAILED on {} - Tech says: \"{}\" - Labor cost: ${:.2} ({:.1} hours @ ${}/hour)",
                charger_id,
                failure_reason,
                labor_cost,
                tech_state.job_time_elapsed / 3600.0,
                rate.hourly()
            );

            // Send failure event
            repair_failed_events.write(RepairFailedEvent {
                charger_entity,
                charger_id: charger_id.clone(),
                repair_cost: labor_cost,
                failure_reason: failure_reason.clone(),
            });

            // Clear target_charger NOW (before writing dispatch event) so the re-dispatch
            // isn't rejected as a duplicate. The cleanup system will handle the rest.
            if let Some(request_id) = active_request_id {
                let _ =
                    repair_requests.mark_retry_needed(request_id, Some(game_clock.total_game_time));
                tech_state.clear_active_request();
            }

            // If O&M Optimize tier is active, automatically re-dispatch
            let has_auto_dispatch = multi_site
                .get_site(belongs.site_id)
                .map(|site| site.site_upgrades.oem_tier.has_auto_dispatch())
                .unwrap_or(false);

            if has_auto_dispatch {
                info!(
                    "O&M Optimize auto-dispatching technician for retry on {}",
                    charger_id
                );
                if let Some(request_id) = active_request_id {
                    dispatch_events.write(TechnicianDispatchEvent {
                        request_id,
                        charger_entity,
                        charger_id,
                    });
                }
            }
        } else {
            if charger.current_fault.is_none() {
                // Elective work has no fault to clear or reputation to award.
                repair_requests.resolve_for_charger(
                    charger_entity,
                    resolved_at,
                    RepairResolution::Resolved,
                );
            } else {
                completion.finish(
                    &mut commands,
                    charger_entity,
                    &mut charger,
                    multi_site.get_site(belongs.site_id),
                    game_clock.total_game_time,
                    &mut game_state,
                    &mut repair_requests,
                    repair_cost,
                );
            }

            // Spawn burst of floating wrenches at charger's world position
            crate::systems::sprite::spawn_wrench_burst(
                &mut commands,
                &image_assets,
                &images,
                global_transform.translation(),
            );

            info!(
                "Repair SUCCESS on {} - Net repair cost: ${:.2}, elapsed: {:.1} hours, downtime: {:.0}s, reliability: {:.2}",
                charger_id,
                repair_cost,
                tech_state.job_time_elapsed / 3600.0,
                downtime,
                charger.reliability
            );
        }

        // Record current site location — job just completed here regardless of outcome.
        tech_state.complete_job_at(completed_site_id);

        // Check whether another job is already queued at the same site.  If so,
        // redirect the technician directly to the next charger instead of routing
        // them to the exit and re-entering from scratch.
        let same_site_idx = match next_release(&tech_state, &repair_requests) {
            Some(i) => (tech_state.dispatch_queue[i].site_id == completed_site_id).then_some(i),
            None => tech_state.find_same_site_dispatch_index(completed_site_id),
        };

        // Validate that the found dispatch still needs a technician before committing.
        let next_same_site = same_site_idx.and_then(|idx| {
            let queued = &tech_state.dispatch_queue[idx];
            let (next_charger, next_transform, belongs) =
                charger_queries.p0().get_inner(queued.charger_entity).ok()?;
            let job = queued_job(queued, &next_charger, belongs.site_id, &repair_requests)?;
            let target_bay = multi_site.get_site(belongs.site_id).map(|site| {
                if let Some(pos) = next_charger.grid_position {
                    resolve_technician_target_bay(&site.grid, pos)
                } else {
                    let charger_world = Vec2::new(
                        next_transform.translation().x - site.world_offset().x,
                        next_transform.translation().y - site.world_offset().y,
                    );
                    resolve_technician_target_bay(
                        &site.grid,
                        SiteGrid::world_to_grid(charger_world),
                    )
                }
            });
            Some((idx, job, target_bay, next_charger))
        });

        let mut chained_to_next_job = false;

        if let Some((idx, next_job, next_target_bay, mut next_charger)) = next_same_site {
            // --- Same-site job chaining ---
            if let Some(bay) = next_target_bay {
                let Some(next_dispatch) = tech_state.dispatch_queue.remove(idx) else {
                    return;
                };

                let continue_on_site = multi_site.viewed_site_id == Some(completed_site_id)
                    || (approach.is_some()
                        && matches!(
                            next_job,
                            Job::Service(_) | Job::Fault(FaultType::StuckConnector)
                        ));
                let next_status = if continue_on_site {
                    RepairRequestStatus::WalkingOnSite
                } else {
                    RepairRequestStatus::WaitingAtSite
                };

                if !repair_requests.set_status(next_dispatch.request_id, next_status) {
                    warn!(
                        "Skipping same-site technician chain for {} because request {:?} is no longer open",
                        next_dispatch.charger_id, next_dispatch.request_id
                    );
                } else {
                    let job = start_job(
                        &mut game_state,
                        &profile,
                        &next_dispatch,
                        next_job,
                        &mut next_charger,
                        &multi_site,
                        &mut repair_requests,
                    );
                    tech_state.set_same_site_job(
                        next_dispatch.request_id,
                        next_dispatch.charger_entity,
                        next_dispatch.site_id,
                        job.repair_duration,
                    );
                    if !continue_on_site {
                        tech_state.set_waiting_at_site_job(
                            next_dispatch.request_id,
                            next_dispatch.charger_entity,
                            next_dispatch.site_id,
                            job.repair_duration,
                        );
                    }
                    chained_to_next_job = true;

                    info!(
                        "Technician chaining to next job at same site: {} (repair: {:.0}s, cost: ${:.2})",
                        job.charger_id, job.repair_duration, job.dispatch_cost
                    );

                    // Redirect the on-site technician entity to the new charger.
                    if continue_on_site {
                        for (
                            tech_entity,
                            mut technician,
                            mut movement,
                            mut emotion,
                            _tech_belongs,
                            _agent_pos,
                        ) in technicians.iter_mut()
                        {
                            if technician.target_charger == charger_entity {
                                technician.target_charger = next_dispatch.charger_entity;
                                technician.target_bay = Some(bay);
                                technician.phase = TechnicianPhase::WalkingToCharger;
                                movement.phase = TechnicianPhase::WalkingToCharger;
                                emotion.set_reason(
                                    TechnicianEmotionReason::NextJob,
                                    game_clock.total_real_time,
                                );
                                route_technician(
                                    commands.entity(tech_entity),
                                    bay,
                                    approach.is_some(),
                                );
                                info!(
                                    "Technician pathfinding to next charger at ({}, {})",
                                    bay.0, bay.1
                                );
                                break;
                            }
                        }
                    }
                }
            } else if let Some(queued) = tech_state.dispatch_queue.get(idx) {
                warn!(
                    "Next charger {} could not be routed on-site, leaving it queued",
                    queued.charger_id
                );
            }
        }

        if !chained_to_next_job {
            // --- Normal exit routing ---
            tech_state.begin_leaving_site(completed_site_id);
            if is_viewed_site_active_job(&tech_state, &multi_site) {
                let mut routed_to_exit = false;

                for (tech_entity, mut technician, mut movement, mut emotion, belongs, _agent_pos) in
                    technicians.iter_mut()
                {
                    if technician.target_charger == charger_entity {
                        let exit_pos = multi_site
                            .get_site(belongs.site_id)
                            .map(|site| site.grid.exit_pos)
                            .unwrap_or((15, 11));

                        movement.phase = TechnicianPhase::WalkingToExit;
                        technician.phase = TechnicianPhase::WalkingToExit;

                        route_technician(
                            commands.entity(tech_entity),
                            exit_pos,
                            approach.is_some(),
                        );

                        let emotion_reason = if repair_failed {
                            TechnicianEmotionReason::RepairFailed
                        } else {
                            TechnicianEmotionReason::RepairComplete
                        };
                        emotion.set_reason(emotion_reason, game_clock.total_real_time);

                        info!(
                            "Technician pathfinding to exit at ({}, {})",
                            exit_pos.0, exit_pos.1
                        );
                        routed_to_exit = true;
                        break;
                    }
                }

                if !routed_to_exit {
                    warn!(
                        "Technician completed job at viewed site {:?} but had no avatar to route to exit; leaving queued work pending",
                        completed_site_id
                    );
                }
            }
        }
    }
}
