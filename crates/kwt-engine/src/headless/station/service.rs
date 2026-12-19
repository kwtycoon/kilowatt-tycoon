//! On-site service for a single station. The host decides when to dispatch.
use super::StationSite;
use crate::{
    charger::Charger,
    clock::GameClock,
    lifecycle::ScriptRandom,
    schedule::{self, GameSystemSet},
    site::{BelongsToSite, SiteId},
    technician::*,
};
use bevy::prelude::*;
use rand::Rng;

impl ServiceSites for StationSite {
    fn viewed(&self) -> Option<SiteId> {
        Some(self.id)
    }
    fn site(&self, id: SiteId) -> Option<ServiceSite<'_>> {
        (id == self.id).then_some(ServiceSite {
            grid: &self.grid,
            offset: Vec2::ZERO,
            root: self.root,
        })
    }
    fn policy(&self, _: SiteId) -> RepairPolicy {
        RepairPolicy {
            fixed_duration_secs: self
                .fixed_repair_ticks
                .map(|n| n as f32 / crate::period::HZ as f32),
            failure_chance: if self.fixed_repair_ticks.is_some() {
                0.
            } else {
                repair_failure_chance(self.maintenance)
            },
            ..default()
        }
    }
    fn between(&self, _: SiteId, _: SiteId) -> f32 {
        0.
    }
}

// Each unit already records repair costs. Hosts settle those readings themselves.
struct UnitAccounting;
impl RepairLedger for UnitAccounting {
    fn dispatched(&mut self) {}
    fn expense(&mut self, _: Expense, _: f32, _: f32) {}
}

pub(super) fn install(app: &mut App) {
    schedule::crew(app, sync, walk, arrive);
    app.init_resource::<RepairRequestRegistry>()
        .init_resource::<TechnicianApproach>()
        .add_message::<TechnicianDispatchEvent>()
        .add_systems(
            Update,
            (reconcile, work)
                .chain()
                .in_set(GameSystemSet::ActionExecution),
        );
}
fn reconcile(
    mut registry: ResMut<RepairRequestRegistry>,
    clock: Res<GameClock>,
    mut units: Query<(Entity, &mut Charger, &BelongsToSite)>,
) {
    for (id, c, owner) in &mut units {
        registry.reconcile(id, c, owner.site_id, clock.total_game_time);
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    mut commands: Commands,
    mut jobs: MessageReader<TechnicianDispatchEvent>,
    mut service: FieldService<()>,
    site: Res<StationSite>,
    clock: Res<GameClock>,
    time: Res<Time>,
    access: ServiceAccess,
    mut crew: Crew,
    mut rng: ResMut<ScriptRandom>,
) {
    let tick = ServiceTick {
        now: clock.total_game_time,
        seconds: time.delta_secs(),
        hands_on_seconds: time.delta_secs(),
    };
    for event in jobs.read() {
        service.admit(event, tick.now, |_, _| ());
    }
    service.dispatch(&*site, &mut UnitAccounting, tick.now);
    if let Some(dest) = service.travel(&*site, &mut UnitAccounting, &access, tick) {
        dest.spawn(&mut commands, access.on_foot());
    }
    // Keep scripted work on the fixed-step grid. Repeated f32 subtraction
    // over a multi-hour visit would otherwise accumulate several seconds.
    let mut tick = tick;
    if let (Some(work), Some(left)) = (site.fixed_repair_ticks, service.tech.repair_remaining()) {
        let hz = crate::period::HZ as f32;
        let remaining = (left * hz).round();
        let next = (remaining - 1.).max(0.) / hz;
        // Bill the actual transfer once. Recompute from integral ticks so
        // long jobs never drift by cents through accumulated f32 time.
        service.tech.job_time_elapsed =
            (site.repair_travel_ticks as f32 + work as f32 - remaining) / hz;
        tick.seconds = (left - next).max(0.);
        tick.hands_on_seconds = tick.seconds;
    }
    if let Some((outcome, next)) = service.repair(
        &*site,
        &mut UnitAccounting,
        &access,
        tick,
        |a| crew.ready(a),
        || rng.0.random::<f32>(),
    ) {
        crew.redirect(&mut commands, outcome.assignment, next, access.on_foot());
    }
}
fn sync(
    mut commands: Commands,
    mut service: FieldService<()>,
    site: Res<StationSite>,
    workers: Query<Entity, With<Technician>>,
    access: ServiceAccess,
) {
    if workers.is_empty()
        && service.visible(site.viewed(), &access)
        && let Some(dest) = service.resume(|id| site.site(id), &access)
    {
        dest.spawn(&mut commands, access.on_foot());
    }
}
fn walk(crew: Pedestrians, site: Res<StationSite>) {
    crew.advance(|n| {
        site.grid
            .get_tile(n.x, n.y)
            .is_some_and(|tile| tile.content.is_driveable())
    });
}
fn arrive(
    mut commands: Commands,
    mut tech: ResMut<TechnicianState>,
    site: Res<StationSite>,
    mut registry: ResMut<RepairRequestRegistry>,
    mut arrivals: Arrivals,
) {
    arrivals.update(
        &mut commands,
        &mut tech,
        &mut registry,
        |_| site.grid.exit_pos,
        |_| {},
    );
}
