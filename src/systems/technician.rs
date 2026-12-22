//! Technician dispatch and repair systems
//!
//! The flat game uses Northstar. A live 3D site supplies a pedestrian route
//! so technicians can walk up to a cabinet beside an occupied parking bay.

use bevy::prelude::*;
use kwt_engine::headless::RepairBill;
pub use kwt_engine::technician::TechnicianWalk;
use kwt_engine::technician::{
    Arrivals, Attempt, Crew, FieldService, NextStop, RepairPolicy, ServiceAccess, ServiceSite,
    ServiceSites, ServiceTick, WalkToJob,
};

use crate::components::charger::Charger;
use crate::components::emotion::{TechnicianEmotion, TechnicianEmotionReason};
use crate::components::technician::Technician;
use crate::components::{BelongsToSite, ConnectorOperation, FaultType, PlugPhase};
use crate::events::{
    ChargerFaultEvent, ChargerFaultResolvedEvent, RepairCompleteEvent, RepairFailedEvent,
    SiteSoldEvent, TechnicianDispatchEvent,
};
use crate::resources::{
    CharacterKind, GameClock, GameState, MultiSiteManager, PlayerProfile, RepairRequest,
    RepairRequestId, RepairRequestRegistry, RepairResolution, SelectedChargerEntity, SiteId,
    TechnicianRate, TechnicianState, calculate_travel_time,
};
use rand::Rng;

mod cleanup;
mod dispatch;
pub(crate) mod hero;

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
pub(crate) use kwt_engine::technician::{labour_bill, parts_bill};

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

type Service<'w, 's> = FieldService<'w, 's, CharacterKind, TechnicianRate>;

use kwt_company::systems::technician as service;
pub(crate) use service::policy;
pub use service::repair_duration;
pub(crate) use service::work_duration;

fn service_site(site: &crate::resources::SiteState) -> ServiceSite<'_> {
    ServiceSite {
        grid: &site.grid,
        root: site.root_entity,
        offset: site.world_offset(),
    }
}

struct Sites<'a>(&'a MultiSiteManager, &'a PlayerProfile);
impl ServiceSites for Sites<'_> {
    fn viewed(&self) -> Option<SiteId> {
        self.0.viewed_site_id
    }
    fn site(&self, id: SiteId) -> Option<ServiceSite<'_>> {
        self.0.get_site(id).map(service_site)
    }
    fn policy(&self, id: SiteId) -> RepairPolicy {
        policy(self.0.get_site(id), self.1)
    }
    fn between(&self, origin: SiteId, destination: SiteId) -> f32 {
        between(origin, destination, self.0)
    }
}
fn service_tick(clock: &GameClock, time: &Time) -> ServiceTick {
    let rate = clock.speed.multiplier();
    ServiceTick {
        now: clock.total_game_time,
        seconds: time.delta_secs() * rate,
        hands_on_seconds: time.delta_secs() * rate.min(240. * clock.speed.drama_multiplier()),
    }
}
pub(crate) fn travel_seconds(
    origin: Option<SiteId>,
    destination: SiteId,
    sites: &MultiSiteManager,
) -> f32 {
    kwt_engine::technician::travel_seconds(origin, destination, |from, to| between(from, to, sites))
}

/// The labour a player approves with Send again, as the engine will bill it.
/// The notice and the charger's inspector both show this price.
pub fn return_visit_price(
    request: &RepairRequest,
    tech: &TechnicianState,
    sites: &MultiSiteManager,
    profile: &PlayerProfile,
) -> Option<f32> {
    request.return_visit_bill(
        &mut RepairBill::default(),
        policy(sites.get_site(request.site_id), profile),
        travel_seconds(tech.next_trip_origin(), request.site_id, sites),
    )
}

fn between(origin: SiteId, destination: SiteId, sites: &MultiSiteManager) -> f32 {
    let archetype = |id| {
        sites
            .get_site(id)
            .map_or(crate::resources::SiteArchetype::ParkingLot, |s| s.archetype)
    };
    calculate_travel_time(archetype(origin), archetype(destination))
}

fn spawn_worker(
    commands: &mut Commands,
    dest: WalkToJob,
    access: &ServiceAccess,
    clock: &GameClock,
) {
    let entity = dest.spawn(commands, access.on_foot());
    commands.entity(entity).insert(TechnicianEmotion::new(
        TechnicianEmotionReason::ArrivingAtSite,
        clock.total_real_time,
    ));
}

pub fn technician_travel_system(
    mut commands: Commands,
    mut service: Service,
    clock: Res<GameClock>,
    time: Res<Time>,
    sites: Res<MultiSiteManager>,
    profile: Res<PlayerProfile>,
    mut game: ResMut<GameState>,
    access: ServiceAccess,
) {
    if !clock.is_paused()
        && let Some(dest) = service.travel(
            &Sites(&sites, &profile),
            &mut *game,
            &access,
            service_tick(&clock, &time),
        )
    {
        spawn_worker(&mut commands, dest, &access, &clock);
    }
}

pub fn sync_viewed_technician_avatar_system(
    mut commands: Commands,
    mut service: Service,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    workers: Query<Entity, With<Technician>>,
    access: ServiceAccess,
) {
    if !service.visible(sites.viewed_site_id, &access) {
        for id in &workers {
            commands.entity(id).try_despawn();
        }
        return;
    }
    if workers.is_empty()
        && let Some(dest) = service.resume(|id| sites.get_site(id).map(service_site), &access)
    {
        spawn_worker(&mut commands, dest, &access, &clock);
    }
}

/// The flat game follows Northstar. Pedestrian hosts supply their own route.
pub fn technician_movement_system(
    walkers: kwt_engine::technician::Walkers,
    game_clock: Res<GameClock>,
    build_state: Res<crate::resources::BuildState>,
) {
    if !game_clock.is_paused() && build_state.is_open {
        walkers.advance(game_clock.speed.visual_multiplier());
    }
}

pub fn technician_arrival_detection(
    mut commands: Commands,
    mut tech: ResMut<TechnicianState>,
    clock: Res<GameClock>,
    build: Res<crate::resources::BuildState>,
    sites: Res<MultiSiteManager>,
    mut registry: ResMut<RepairRequestRegistry>,
    mut arrivals: Arrivals,
    mut emotions: Query<&mut TechnicianEmotion>,
) {
    if !build.is_open {
        return;
    }
    arrivals.update(
        &mut commands,
        &mut tech,
        &mut registry,
        |id| sites.get_site(id).map_or((15, 11), |s| s.grid.exit_pos),
        |id| {
            if let Ok(mut emotion) = emotions.get_mut(id) {
                emotion.set_reason(
                    TechnicianEmotionReason::StartingRepair,
                    clock.total_real_time,
                );
            }
        },
    );
}

/// The engine revalidates the order, advances billable work and routes
/// the worker. The host posts receipts, retry messages and visual cues.
pub fn technician_repair_system(
    mut commands: Commands,
    mut service: Service,
    mut crew: Crew,
    access: ServiceAccess,
    clock: Res<GameClock>,
    time: Res<Time>,
    sites: Res<MultiSiteManager>,
    profile: Res<PlayerProfile>,
    mut game: ResMut<GameState>,
    mut completion: CompletedRepairs,
    mut failed: MessageWriter<RepairFailedEvent>,
    mut scripted: Option<ResMut<super::ScriptRandom>>,
    mut emotions: Query<&mut TechnicianEmotion>,
    (transforms, art, images): (
        Query<&GlobalTransform>,
        Option<Res<crate::resources::ImageAssets>>,
        Option<Res<Assets<Image>>>,
    ),
) {
    if clock.is_paused() {
        return;
    }
    let Some((outcome, next)) = service.repair(
        &Sites(&sites, &profile),
        &mut *game,
        &access,
        service_tick(&clock, &time),
        |a| crew.ready(a),
        || {
            scripted
                .as_mut()
                .map_or_else(rand::random, |r| r.0.random::<f32>())
        },
    ) else {
        return;
    };
    let a = outcome.assignment;
    let reason = match outcome.result {
        Attempt::Failed { .. } => {
            // Another visit waits for the player's approval.
            let return_cost = service
                .registry
                .get(a.id)
                .and_then(|r| return_visit_price(r, &service.tech, &sites, &profile))
                .unwrap_or_default();
            failed.write(RepairFailedEvent {
                charger_entity: a.entity,
                charger_id: outcome.charger_id.clone(),
                return_cost,
                failure_reason: get_failure_message(),
            });
            TechnicianEmotionReason::RepairFailed
        }
        Attempt::Repaired { .. } | Attempt::Serviced { .. } => {
            if let Attempt::Repaired { cost } = outcome.result {
                completion.notify(
                    &mut commands,
                    a.entity,
                    &outcome.charger_id,
                    &mut game,
                    cost,
                );
            }
            if let (Some(art), Some(images), Ok(transform)) =
                (&art, &images, transforms.get(a.entity))
            {
                crate::systems::sprite::spawn_wrench_burst(
                    &mut commands,
                    art,
                    images,
                    transform.translation(),
                );
            }
            TechnicianEmotionReason::RepairComplete
        }
    };
    if let Some(id) = crew.redirect(&mut commands, a, next, access.on_foot())
        && let Ok(mut emotion) = emotions.get_mut(id)
    {
        emotion.set_reason(
            if matches!(next, NextStop::Charger { .. }) {
                TechnicianEmotionReason::NextJob
            } else {
                reason
            },
            clock.total_real_time,
        );
    }
}
