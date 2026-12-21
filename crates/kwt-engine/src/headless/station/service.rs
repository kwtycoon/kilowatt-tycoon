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

/// The host selects the labour rate at booking. Keep only the percentage in
/// a headless request, so service can use the standard quote and warranty
/// logic without depending on character or presentation types.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct LabourPercent(pub u16);

impl Default for LabourPercent {
    fn default() -> Self {
        Self(100)
    }
}

impl LabourRate for LabourPercent {
    fn multiplier(self) -> f32 {
        f32::from(self.0) / 100.
    }
}

pub type StationRepairs = RepairRequestRegistry<LabourPercent>;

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
            ..self.policy.repair
        }
    }
    fn between(&self, _: SiteId, _: SiteId) -> f32 {
        0.
    }
}

/// The station has one field worker. Keep the gross expenses and warranty
/// credits for their current visit until the network settles the attempt.
/// This includes parts bought before a checkpoint and labour paid after it.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepairBill(Vec<(Expense, f32, f32)>);

impl RepairLedger for RepairBill {
    fn dispatched(&mut self) {}
    fn expense(&mut self, kind: Expense, gross: f32, recovery: f32) {
        self.0.push((kind, gross, recovery));
    }
}

impl RepairBill {
    pub fn expenses(&self) -> &[(Expense, f32, f32)] {
        &self.0
    }

    /// Round each debit and each warranty credit exactly as the company
    /// ledger posts it. Neither earlier visits nor unrounded cabinet totals
    /// contribute to this invoice.
    pub fn net_cents(&self) -> i64 {
        use crate::metering::to_decimal;
        use rust_decimal::{Decimal, prelude::ToPrimitive};

        let net: Decimal = self
            .expenses()
            .iter()
            .map(|&(_, gross, recovery)| to_decimal(gross) - to_decimal(recovery))
            .sum();
        (net * Decimal::from(100))
            .to_i64()
            .expect("repair invoice fits in cents")
    }
}

pub(super) fn install(app: &mut App) {
    schedule::crew(app, sync, walk, arrive);
    app.init_resource::<StationRepairs>()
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
    mut registry: ResMut<StationRepairs>,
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
    mut service: FieldService<(), LabourPercent>,
    mut site: ResMut<StationSite>,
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
    let mut bill = std::mem::take(&mut site.repair_bill);
    for event in jobs.read() {
        bill.0.clear();
        service.admit(event, tick.now, |_, _| FieldQuote {
            rate: LabourPercent::default(),
            warranty: site.policy.repair.warranty,
        });
    }
    service.dispatch(&*site, &mut bill, tick.now);
    // The network has already moved the worker to this lot. Include the
    // actual transfer in the bill once, without making them travel twice.
    if site.fixed_repair_ticks.is_none()
        && site.repair_travel_ticks > 0
        && service.tech.active_request_id().is_some()
    {
        service.tech.job_time_elapsed +=
            std::mem::take(&mut site.repair_travel_ticks) as f32 / crate::period::HZ as f32;
    }
    if let Some(dest) = service.travel(&*site, &mut bill, &access, tick) {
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
        &mut bill,
        &access,
        tick,
        |a| crew.ready(a),
        || rng.0.random::<f32>(),
    ) {
        crew.redirect(&mut commands, outcome.assignment, next, access.on_foot());
    }
    site.repair_bill = bill;
}
fn sync(
    mut commands: Commands,
    mut service: FieldService<(), LabourPercent>,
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
    mut registry: ResMut<StationRepairs>,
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
