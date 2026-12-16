//! Convert live faults into orders and approved orders into technician trips.
//! The request registry owns approval and payment history. The runtime
//! queue can be reconstructed from it after travel, sales and reloads.
use super::*;

fn resolve_skipped_dispatch(
    dispatch: &QueuedDispatch,
    repair_requests: &mut RepairRequestRegistry,
    game_clock: &GameClock,
    resolution: RepairResolution,
) {
    if let Some(request) = repair_requests.get(dispatch.request_id)
        && request.status.is_open()
        && request.charger_entity == dispatch.charger_entity
        && request.site_id == dispatch.site_id
        && request.charger_id == dispatch.charger_id
    {
        repair_requests.resolve(dispatch.request_id, game_clock.total_game_time, resolution);
    }
}

fn is_recoverable_request_status(
    status: RepairRequestStatus,
    last_dispatch_at: Option<f32>,
) -> bool {
    matches!(
        status,
        RepairRequestStatus::NeedsRetry
            | RepairRequestStatus::WaitingForBay
            | RepairRequestStatus::Queued
    ) || matches!(status, RepairRequestStatus::OpenDiscovered) && last_dispatch_at.is_some()
}

pub fn reconcile_repair_requests_system(
    mut chargers: Query<(Entity, &mut Charger, &BelongsToSite)>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    game_clock: Res<GameClock>,
) {
    for (charger_entity, mut charger, belongs) in &mut chargers {
        if let Some(r) = repair_requests.active_for_charger(charger_entity)
            && let Some(call) = r.service
        {
            if call.matches(r, &charger, belongs.site_id) {
                continue;
            }
            repair_requests.resolve_for_charger(
                charger_entity,
                game_clock.total_game_time,
                RepairResolution::Cancelled,
            );
        }
        if charger.connectors.callout.is_some() {
            charger.connectors.callout = None;
        }

        let Some(fault_type) = charger.current_fault else {
            let _ = repair_requests.resolve_for_charger(
                charger_entity,
                game_clock.total_game_time,
                RepairResolution::Resolved,
            );
            continue;
        };

        if !fault_type.requires_technician() {
            let _ = repair_requests.resolve_for_charger(
                charger_entity,
                game_clock.total_game_time,
                RepairResolution::Cancelled,
            );
            continue;
        }

        repair_requests.observe_fault(
            charger_entity,
            belongs.site_id,
            &charger,
            game_clock.total_game_time,
            RepairRequestSource::Reconciliation,
        );

        if charger.fault_discovered || charger.fault_is_detected {
            let source = if charger.fault_is_detected {
                RepairRequestSource::OemDetection
            } else {
                RepairRequestSource::DriverDiscovery
            };
            let discovered_at = charger
                .fault_detected_at
                .unwrap_or(game_clock.total_game_time);
            let _ = repair_requests.mark_discovered(charger_entity, discovered_at, source);
        }
    }
}

/// A driver still attached at closing needs someone on the lot before the
/// vehicle can leave. Use the real work queue, travel and billing paths.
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
        if op.phase != PlugPhase::Stuck || tech.is_charger_queued(op.charger) {
            continue;
        }
        let Some(request) = registry.active_for_charger(op.charger) else {
            continue;
        };
        if request.fault_type == Some(FaultType::StuckConnector)
            && !hero
                .as_ref()
                .is_some_and(|h| h.guards(request.site_id, op.charger))
        {
            jobs.write(TechnicianDispatchEvent {
                charger_entity: op.charger,
                charger_id: request.charger_id.clone(),
                request_id: request.id,
            });
        }
    }
}

/// O&M Optimize auto-dispatch system - automatically dispatches technician when a fault occurs.
///
/// When O&M Optimize tier is active, this system listens for ChargerFaultEvent and
/// automatically dispatches a technician if the fault requires one.
pub fn om_auto_dispatch_system(
    mut fault_events: MessageReader<ChargerFaultEvent>,
    mut dispatch_events: MessageWriter<TechnicianDispatchEvent>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    multi_site: Res<MultiSiteManager>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    hero: Option<Res<crate::resources::HeroAssignment>>,
) {
    for event in fault_events.read() {
        // Check if charger still exists and get its site
        let Ok((charger, belongs)) = chargers.get(event.charger_entity) else {
            continue;
        };

        // Auto-dispatch requires O&M Optimize tier
        let has_auto_dispatch = multi_site
            .get_site(belongs.site_id)
            .map(|site| site.site_upgrades.oem_tier.has_auto_dispatch())
            .unwrap_or(false);

        if !has_auto_dispatch
            || (event.fault_type == FaultType::StuckConnector
                && hero
                    .as_ref()
                    .is_some_and(|h| h.guards(belongs.site_id, event.charger_entity)))
        {
            continue;
        }

        // A delayed notification must not dispatch for a replacement fault.
        if event.charger_id != charger.id || charger.current_fault != Some(event.fault_type) {
            continue;
        }
        let Some(request_id) = repair_requests.observe_fault(
            event.charger_entity,
            belongs.site_id,
            charger,
            charger.fault_detected_at.unwrap_or_default(),
            RepairRequestSource::AutoDispatch,
        ) else {
            continue;
        };
        let _ = repair_requests.mark_discovered(
            event.charger_entity,
            charger.fault_detected_at.unwrap_or_default(),
            RepairRequestSource::OemDetection,
        );

        // Automatically dispatch technician
        info!(
            "O&M Optimize auto-dispatching technician for {} (fault: {:?})",
            event.charger_id, event.fault_type
        );

        dispatch_events.write(TechnicianDispatchEvent {
            charger_entity: event.charger_entity,
            charger_id: event.charger_id.clone(),
            request_id,
        });
    }
}

/// Handle technician dispatch requests
///
/// This system queues all incoming dispatch requests, then starts the next job
/// if the technician is idle. This ensures dispatch requests are never dropped
/// even when the technician is busy.
pub fn dispatch_technician_system(
    mut dispatch_events: MessageReader<TechnicianDispatchEvent>,
    hero: Option<Res<crate::resources::HeroAssignment>>,
    build: Option<Res<crate::resources::BuildState>>,
    mut tech_state: ResMut<TechnicianState>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    multi_site: Res<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    profile: Res<crate::resources::PlayerProfile>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    game_clock: Res<GameClock>,
) {
    // Step 1: Queue all incoming dispatch events (validates charger still needs repair)
    for event in dispatch_events.read() {
        // Validate charger exists and still needs a technician
        let Ok((charger, belongs)) = chargers.get(event.charger_entity) else {
            warn!(
                "Technician dispatch requested for non-existent charger {}",
                event.charger_id
            );
            continue;
        };

        if charger.connectors.service || charger.connectors.callout.is_some() {
            continue;
        }
        // A message is a request, never authority to mutate an unrelated
        // registry entry. Check it before marking discovery or reserving work.
        if event.charger_id != charger.id
            || !charger
                .current_fault
                .is_some_and(|fault| fault.requires_technician())
            || !repair_requests
                .active_for_charger(event.charger_entity)
                .is_some_and(|request| {
                    request.id == event.request_id
                        && request.service.is_none()
                        && request.matches_charger(charger, belongs.site_id)
                })
        {
            continue;
        }

        let _ = repair_requests.mark_discovered(
            event.charger_entity,
            charger
                .fault_detected_at
                .unwrap_or(game_clock.total_game_time),
            RepairRequestSource::ManualDispatch,
        );
        let request_queued = repair_requests.queue(
            event.request_id,
            game_clock.total_game_time,
            RepairRequestSource::ManualDispatch,
        );

        if !request_queued {
            warn!(
                "Technician dispatch ignored for {} because repair request {:?} is not queueable",
                event.charger_id, event.request_id
            );
            continue;
        }

        if let Some(request) = repair_requests.get_mut(event.request_id) {
            request.field_rate.get_or_insert_with(|| {
                TechnicianRate::quote(
                    charger,
                    profile.character,
                    hero.as_ref()
                        .is_some_and(|h| h.guards(belongs.site_id, event.charger_entity)),
                )
            });
        }

        // Queue the dispatch (skips duplicates)
        if tech_state.queue_dispatch(
            event.request_id,
            event.charger_entity,
            event.charger_id.clone(),
            belongs.site_id,
        ) {
            info!(
                "Queued technician dispatch for charger {}",
                event.charger_id
            );
        } else {
            info!(
                "Charger {} already queued or being serviced",
                event.charger_id
            );
        }
    }

    // A request made before opening must survive beyond the message's
    // two frames. Match Garage bookings: no travel or parts bill until open.
    if game_clock.is_paused() || build.is_some_and(|b| !b.is_open) {
        return;
    }

    reprioritize_viewed_site_work(
        &mut tech_state,
        &chargers.as_readonly(),
        &multi_site,
        &mut repair_requests,
    );

    // Step 2: If technician is idle, start the next job from the queue
    start_next_queued_job(
        &mut tech_state,
        &mut chargers,
        &multi_site,
        &mut game_state,
        &profile,
        &mut repair_requests,
        &game_clock,
    );
}

/// Rebuild transient dispatch queue entries from durable repair requests.
///
/// This keeps retryable work and day-end interrupted work recoverable even when
/// the on-screen technician entity or transient queue state has been cleared.
pub fn recover_dispatchable_requests_system(
    mut tech_state: ResMut<TechnicianState>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    game_clock: Res<GameClock>,
    access: crate::systems::garage::Clearance,
    drivers: Query<&crate::components::Driver>,
    sites: Option<Res<MultiSiteManager>>,
) {
    let mut candidate_ids: Vec<RepairRequestId> = repair_requests
        .active()
        .filter(|r| {
            is_recoverable_request_status(r.status, r.last_dispatch_at)
                && !tech_state.is_charger_queued(r.charger_entity)
        })
        .map(|request| request.id)
        .collect();

    // Same-frame openings and overnight requests retain booking order.
    candidate_ids.sort_unstable_by_key(|id| id.0);
    for request_id in candidate_ids {
        let Some(request) = repair_requests.get(request_id).cloned() else {
            continue;
        };

        let Ok((charger, belongs)) = chargers.get(request.charger_entity) else {
            continue;
        };
        if charger.connectors.service {
            continue;
        }
        if request.status == RepairRequestStatus::WaitingForBay {
            let Some(site) = sites.as_deref().and_then(|s| s.get_site(request.site_id)) else {
                continue;
            };
            if access.status(request.charger_entity, charger, site, &drivers)
                != crate::systems::garage::BayStatus::Free
            {
                continue;
            }
        }

        let valid = match request.service {
            Some(call) => call.matches(&request, charger, belongs.site_id),
            None => {
                charger
                    .current_fault
                    .is_some_and(|f| f.requires_technician())
                    && request.matches_charger(charger, belongs.site_id)
            }
        };
        if !valid {
            continue;
        }

        let source = if request.status == RepairRequestStatus::NeedsRetry {
            RepairRequestSource::Retry
        } else {
            request.source
        };

        // The durable queue can outlive a transient avatar or a superseded
        // job on the same bay. Reattach it without re-approving the order.
        if request.status != RepairRequestStatus::Queued
            && !repair_requests.queue(request_id, game_clock.total_game_time, source)
        {
            continue;
        }

        let _ = tech_state.queue_dispatch(
            request_id,
            request.charger_entity,
            request.charger_id,
            request.site_id,
        );
    }
}

/// Poll until a live job can start or the queue is empty. Stale items can
/// accumulate across a site sale or a reload. Each pass consumes one item.
pub fn start_next_queued_job(
    tech_state: &mut TechnicianState,
    chargers: &mut Query<(&mut Charger, &BelongsToSite)>,
    multi_site: &MultiSiteManager,
    game_state: &mut GameState,
    profile: &crate::resources::PlayerProfile,
    repair_requests: &mut RepairRequestRegistry,
    game_clock: &GameClock,
) {
    if game_clock.is_paused() || !tech_state.is_available() {
        return;
    }

    loop {
        // Take the oldest trapped driver before elective work at any property.
        let rescue = next_release(tech_state, repair_requests);
        let Some(next_dispatch) = rescue
            .and_then(|idx| tech_state.dispatch_queue.remove(idx))
            .or_else(|| tech_state.pop_next_dispatch_for_site(multi_site.viewed_site_id))
        else {
            return;
        };

        // Validate charger still exists and needs repair
        let Ok((mut charger, belongs)) = chargers.get_mut(next_dispatch.charger_entity) else {
            warn!(
                "Queued charger {} no longer exists, skipping",
                next_dispatch.charger_id
            );
            resolve_skipped_dispatch(
                &next_dispatch,
                repair_requests,
                game_clock,
                RepairResolution::Cancelled,
            );
            continue;
        };

        let destination_site_id = belongs.site_id;
        let Some(job) = queued_job(
            &next_dispatch,
            &charger,
            destination_site_id,
            repair_requests,
        ) else {
            if let Some(request) = repair_requests.get(next_dispatch.request_id)
                && request.status.is_open()
            {
                let resolution = if charger.current_fault.is_none() && request.service.is_none() {
                    RepairResolution::Resolved
                } else {
                    RepairResolution::Cancelled
                };
                resolve_skipped_dispatch(&next_dispatch, repair_requests, game_clock, resolution);
            }
            continue;
        };
        let travel_time =
            travel_seconds(tech_state.current_site_id, destination_site_id, multi_site);

        if !repair_requests.set_status(next_dispatch.request_id, RepairRequestStatus::EnRoute) {
            warn!(
                "Queued charger {} no longer has an open repair request, skipping",
                next_dispatch.charger_id
            );
            continue;
        }

        let job = start_job(
            game_state,
            profile,
            &next_dispatch,
            job,
            &mut charger,
            multi_site,
            repair_requests,
        );
        tech_state.begin_en_route(
            next_dispatch.request_id,
            next_dispatch.charger_entity,
            destination_site_id,
            travel_time,
            job.repair_duration,
        );

        if travel_time > 0.0 {
            info!(
                "Technician dispatched to {} at site {:?} - Travel: {:.0}m, Cost: ${:.2}, Repair time: {:.0}s",
                job.charger_id,
                destination_site_id,
                travel_time / 60.0,
                job.dispatch_cost,
                job.repair_duration
            );
        } else {
            info!(
                "Technician already at site {:?}, responding to {} - Cost: ${:.2}, Repair time: {:.0}s",
                destination_site_id, job.charger_id, job.dispatch_cost, job.repair_duration
            );
        }
        return;
    }
}
