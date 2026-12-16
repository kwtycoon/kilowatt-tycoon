//! Retire transient technician state without booking work or billing the company.
//! These systems can run before opening, on a paused lot or at day end.
use super::*;

pub fn cleanup_technicians_on_day_end(
    mut commands: Commands,
    technicians: Query<Entity, With<Technician>>,
    mut tech_state: ResMut<TechnicianState>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
) {
    for entity in &technicians {
        commands.entity(entity).try_despawn();
    }

    repair_requests.reset_for_new_day();
    tech_state.reset_for_new_day();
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

pub fn cleanup_sold_site_technician_state(
    mut commands: Commands,
    mut sold_events: MessageReader<SiteSoldEvent>,
    mut tech_state: ResMut<TechnicianState>,
    technicians: Query<(Entity, &Technician, &BelongsToSite)>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    game_clock: Res<GameClock>,
) {
    for sold in sold_events.read() {
        let stale_request_ids: Vec<RepairRequestId> = repair_requests
            .active()
            .filter(|request| request.site_id == sold.site_id)
            .map(|request| request.id)
            .collect();
        for request_id in stale_request_ids {
            let _ = repair_requests.resolve(
                request_id,
                game_clock.total_game_time,
                RepairResolution::Cancelled,
            );
        }

        tech_state
            .dispatch_queue
            .retain(|queued| queued.site_id != sold.site_id);
        tech_state.clear_current_site_if_matches(sold.site_id);

        for (entity, _technician, belongs) in technicians.iter() {
            if belongs.site_id == sold.site_id {
                commands.entity(entity).try_despawn();
            }
        }

        let abort_active_job = tech_state.destination_site_id() == Some(sold.site_id)
            || tech_state.leaving_site_id() == Some(sold.site_id);

        if abort_active_job {
            tech_state.set_idle();
        }
    }
}

/// Sales can happen before the shift. Drop every missing target, including
/// unbooked faults. Reconciliation will see only the surviving equipment.
pub fn cleanup_sold_charger_references(
    mut commands: Commands,
    mut selected: ResMut<SelectedChargerEntity>,
    mut tech_state: ResMut<TechnicianState>,
    chargers: Query<(), (With<Charger>, With<BelongsToSite>)>,
    technicians: Query<(Entity, &Technician)>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    game_clock: Res<GameClock>,
) {
    if selected.0.is_some_and(|e| !chargers.contains(e)) {
        selected.0 = None;
    }

    let missing: Vec<_> = repair_requests
        .active()
        .filter(|r| !chargers.contains(r.charger_entity))
        .map(|r| r.id)
        .collect();
    for id in missing {
        repair_requests.resolve(id, game_clock.total_game_time, RepairResolution::Cancelled);
    }
    tech_state
        .dispatch_queue
        .retain(|queued| chargers.contains(queued.charger_entity));
    if let Some(target) = tech_state.active_charger()
        && !chargers.contains(target)
    {
        for (entity, technician) in &technicians {
            if technician.target_charger == target {
                commands.entity(entity).try_despawn();
            }
        }
        tech_state.set_idle();
    }
}
