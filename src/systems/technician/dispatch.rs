//! Translate campaign approvals, closing assistance and site access into
//! durable jobs. The headless host submits only calendar-approved orders.
use super::*;

pub fn reconcile_repair_requests_system(
    mut chargers: Query<(Entity, &mut Charger, &BelongsToSite)>,
    mut registry: ResMut<RepairRequestRegistry>,
    clock: Res<GameClock>,
) {
    for (id, c, owner) in &mut chargers {
        registry.reconcile(id, c, owner.site_id, clock.total_game_time);
    }
}

pub fn dispatch_closing_assistance(
    clock: Res<GameClock>,
    stuck: Query<&ConnectorOperation>,
    registry: Res<RepairRequestRegistry>,
    tech: Res<TechnicianState>,
    hero: Option<Res<crate::resources::HeroAssignment>>,
    mut jobs: MessageWriter<TechnicianDispatchEvent>,
) {
    if !clock.day_ending || clock.is_paused() {
        return;
    }
    for op in &stuck {
        if op.phase == PlugPhase::Stuck
            && !tech.is_charger_queued(op.charger)
            && let Some(request) = registry.active_for_charger(op.charger)
            && request.fault_type == Some(FaultType::StuckConnector)
            && !hero
                .as_ref()
                .is_some_and(|h| h.guards(request.site_id, op.charger))
        {
            jobs.write(request.dispatch());
        }
    }
}

pub fn om_auto_dispatch_system(
    mut faults: MessageReader<ChargerFaultEvent>,
    mut jobs: MessageWriter<TechnicianDispatchEvent>,
    units: Query<(&Charger, &BelongsToSite)>,
    sites: Res<MultiSiteManager>,
    mut registry: ResMut<RepairRequestRegistry>,
    hero: Option<Res<crate::resources::HeroAssignment>>,
) {
    for event in faults.read().filter(|event| !event.auto_remediated) {
        let Ok((c, owner)) = units.get(event.charger_entity) else {
            continue;
        };
        let site = owner.site_id;
        if sites
            .get_site(site)
            .is_some_and(|s| s.site_upgrades.oem_tier.has_auto_dispatch())
            && let Some(job) = registry.automatic(
                event,
                c,
                site,
                hero.as_ref()
                    .is_some_and(|h| h.guards(site, event.charger_entity)),
            )
        {
            jobs.write(job);
        }
    }
}

pub fn dispatch_technician_system(
    mut jobs: MessageReader<TechnicianDispatchEvent>,
    hero: Option<Res<crate::resources::HeroAssignment>>,
    build: Option<Res<crate::resources::BuildState>>,
    mut service: Service,
    sites: Res<MultiSiteManager>,
    mut game: ResMut<GameState>,
    profile: Res<PlayerProfile>,
    clock: Res<GameClock>,
) {
    // Freeze rate and coverage even for a booking made before opening. No travel or
    // parts purchase can start until the clock and site are running.
    for event in jobs.read() {
        service.admit(event, clock.total_game_time, |c, site| {
            kwt_engine::technician::FieldQuote {
                rate: TechnicianRate::quote(
                    c,
                    profile.character,
                    hero.as_ref()
                        .is_some_and(|h| h.guards(site, event.charger_entity)),
                ),
                warranty: Sites(&sites, &profile).policy(site).warranty,
            }
        });
    }
    if !clock.is_paused() && build.is_none_or(|b| b.is_open) {
        service.dispatch(&Sites(&sites, &profile), &mut *game, clock.total_game_time);
    }
}

pub fn recover_dispatchable_requests_system(
    mut tech: ResMut<TechnicianState>,
    units: Query<(&Charger, &BelongsToSite)>,
    mut registry: ResMut<RepairRequestRegistry>,
    clock: Res<GameClock>,
    access: crate::systems::garage::Clearance,
    drivers: Query<&crate::components::Driver>,
    sites: Option<Res<MultiSiteManager>>,
) {
    registry.recover(&mut tech, &units, clock.total_game_time, |r, c| {
        sites
            .as_deref()
            .and_then(|s| s.get_site(r.site_id))
            .is_some_and(|site| {
                access.status(r.charger_entity, c, site, &drivers)
                    == crate::systems::garage::BayStatus::Free
            })
    });
}

/// Compatibility entry point for callers with the original split queries.
pub fn start_next_queued_job(
    tech: &mut TechnicianState,
    units: &mut Query<(&mut Charger, &BelongsToSite)>,
    sites: &MultiSiteManager,
    game: &mut GameState,
    profile: &PlayerProfile,
    registry: &mut RepairRequestRegistry,
    clock: &GameClock,
) {
    if !clock.is_paused() {
        registry.start_next(
            tech,
            units,
            &Sites(sites, profile),
            game,
            clock.total_game_time,
        );
    }
}
