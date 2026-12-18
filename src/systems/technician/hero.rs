//! One explicit on-site hardware job. Technicians and operators share
//! request identity, parts accounting, hardware reset and completion events.
use super::*;
use crate::components::{FaultType, SeveredCable};
use crate::resources::{HeroActivity, HeroAssignment, SiteState, Spare, WarrantyTier};

pub(crate) fn parts_bill(
    game: &mut GameState,
    fault: FaultType,
    charger: &Charger,
    warranty: WarrantyTier,
) -> f32 {
    if fault == FaultType::StuckConnector {
        return 0.;
    }
    let gross = fault.parts_price(charger);
    let net = gross * warranty.parts_cost_multiplier(fault);
    if fault == FaultType::CableTheft {
        game.add_cable_theft_cost(gross);
    } else {
        game.add_repair_parts(gross);
    }
    if gross > net {
        game.add_warranty_recovery(gross - net);
    }
    net
}

/// Ordinary field jobs buy parts once, on dispatch or DIY completion.
/// Garage work accounts for its own fitted parts at handback.
pub(super) fn field_parts(
    game: &mut GameState,
    charger: &mut Charger,
    fault: FaultType,
    warranty: WarrantyTier,
) -> f32 {
    let net = parts_bill(game, fault, charger, warranty);
    charger.total_repair_opex += net;
    net
}

/// The ledger needs the full expense and a single warranty credit.
/// Receipts and per-charger OPEX show what the company actually paid.
pub(crate) fn labour_bill(
    game: &mut GameState,
    theft: bool,
    gross: f32,
    warranty: WarrantyTier,
) -> f32 {
    let net = gross * warranty.labor_cost_multiplier();
    if theft {
        game.add_cable_theft_cost(gross);
    } else {
        game.add_repair_labor(gross);
    }
    if gross > net {
        game.add_warranty_recovery(gross - net);
    }
    net
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct CompletedRepairs<'w> {
    repairs: MessageWriter<'w, RepairCompleteEvent>,
    resolved: MessageWriter<'w, ChargerFaultResolvedEvent>,
}

impl CompletedRepairs<'_> {
    pub fn finish(
        &mut self,
        commands: &mut Commands,
        id: Entity,
        c: &mut Charger,
        site: Option<&SiteState>,
        now: f32,
        game: &mut GameState,
        registry: &mut RepairRequestRegistry,
        cost: f32,
    ) {
        let downtime = now - c.fault_occurred_at.unwrap_or(now);
        let recovery = site.map_or(1., |s| {
            s.site_upgrades.oem_tier.reliability_recovery_multiplier()
        });
        c.recover_reliability_fast_fix(downtime, recovery);
        game.record_reputation(crate::resources::ReputationSource::Repair);
        if let Some(fault) = c.current_fault.take() {
            c.repair_connector(fault);
            if fault != FaultType::StuckConnector {
                c.operating_hours = 0.;
            }
        }
        c.fault_discovered = false;
        c.reboot_attempts = 0;
        c.fault_occurred_at = None;
        c.fault_detected_at = None;
        c.fault_is_detected = true;
        commands.entity(id).try_remove::<SeveredCable>();
        registry.resolve_for_charger(id, now, RepairResolution::Resolved);
        self.repairs.write(RepairCompleteEvent {
            charger_entity: id,
            charger_id: c.id.clone(),
            repair_cost: cost,
        });
        self.resolved.write(ChargerFaultResolvedEvent {
            charger_entity: id,
            charger_id: c.id.clone(),
        });
    }
}

/// Time in seconds at normal game speed. Solo jobs take a visible few
/// seconds, with the same relative duration, operator and O&M bonuses.
fn duration(fault: FaultType, site: &SiteState, profile: &crate::resources::PlayerProfile) -> f32 {
    super::repair_duration(fault, Some(site), profile) / 240.
}

pub fn hero_repair_system(
    mut commands: Commands,
    mut hero: ResMut<HeroAssignment>,
    mut sites: ResMut<MultiSiteManager>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    handlers: Query<(Entity, &ConnectorOperation)>,
    contact: Option<Res<crate::resources::ServiceContact>>,
    tech: Res<TechnicianState>,
    profile: Res<crate::resources::PlayerProfile>,
    mut registry: ResMut<RepairRequestRegistry>,
    mut game: ResMut<GameState>,
    clock: Res<GameClock>,
    time: Res<Time>,
    mut completion: CompletedRepairs,
) {
    let Some((site_id, id)) = hero.target() else {
        return;
    };
    let Some(site) = sites.active_site().filter(|s| s.id == site_id) else {
        hero.clear();
        return;
    };
    let Ok((mut c, owner)) = chargers.get_mut(id) else {
        hero.clear();
        return;
    };
    if owner.site_id != site_id || (clock.day_ending && !c.connectors.jammed) {
        hero.clear();
        return;
    }
    if clock.is_paused() || c.connectors.service {
        return;
    }
    // Dispatch wins races with a DIY order. Guarding the bay cannot
    // authorize purchases, touch the equipment or accelerate a paid job.
    if c.connectors.callout.is_some() || tech.is_charger_queued(id) {
        if hero.requested || hero.activity != HeroActivity::Guarding {
            hero.guard_only();
        }
        return;
    }
    let Some(fault) = c.current_fault.filter(FaultType::requires_technician) else {
        if hero.requested || hero.activity != HeroActivity::Guarding {
            hero.guard_only();
        }
        return;
    };
    let operation = handlers.iter().find(|(_, op)| op.charger == id);
    let busy = customer_blocks_phase(&c, operation.map(|(_, op)| op.phase));
    // An operator already posted here can respond to a raised hand. There
    // is no parts approval, and this grant expires with this occurrence.
    if fault == FaultType::StuckConnector {
        hero.requested = true;
    }
    let panel_ready = contact.as_ref().is_none_or(|a| a.at_panel(site_id, id));
    // A repair order belongs to one occurrence. A replacement fault or a
    // closed request must never inherit progress or spending approval.
    let request = registry.active_for_charger(id);
    if hero.request.is_some()
        && (hero.request != request.map(|r| r.id)
            || hero.fault != Some((fault, c.fault_occurred_at)))
    {
        hero.guard_only();
        return;
    }
    if !hero.requested {
        if hero.activity != HeroActivity::Guarding
            && (hero.activity != HeroActivity::NeedsFunds || game.cash >= hero.cost)
        {
            hero.guard_only();
        }
        return;
    }
    // Arrival at a charger alone never supplies parts. Recheck every tick
    // so moving the cart mid-job cannot transfer an approval or a charge.
    let spare = Spare::for_fault(fault);
    if spare.is_some_and(|part| !site.parts_cart.at(c.grid_position) || !site.parts_cart.has(part))
    {
        hero.guard_only();
        return;
    }
    let now = clock.total_game_time;
    let request_id = match request {
        Some(r) if r.matches_charger(&c, site_id) => r.id,
        Some(_) => {
            hero.guard_only();
            return;
        }
        None => registry.create_or_update_for_fault(
            id,
            c.id.clone(),
            site_id,
            fault,
            c.fault_occurred_at.unwrap_or(now),
            RepairRequestSource::Reconciliation,
        ),
    };
    let prepaid = registry.dispatch_costs_recorded(request_id);
    let price = if prepaid {
        0.
    } else {
        HeroAssignment::quote(site, &c).unwrap()
    };
    // A warranty downgrade cannot turn free, authorized work into a bill.
    if hero.request.is_some() && price > hero.cost {
        hero.guard_only();
        return;
    }
    hero.request = Some(request_id);
    hero.fault = Some((fault, c.fault_occurred_at));
    hero.cost = price;
    hero.duration = duration(fault, site, &profile);
    let reaching = fault == FaultType::StuckConnector
        && operation.is_some_and(|(driver, _)| {
            contact
                .as_ref()
                .is_some_and(|a| !a.permits(site_id, id, driver, false))
        });
    if busy || reaching {
        hero.activity = HeroActivity::Waiting;
        return;
    }
    if hero.cost > 0. && game.cash < hero.cost {
        hero.activity = HeroActivity::NeedsFunds;
        hero.requested = false;
        return;
    }
    if fault != FaultType::StuckConnector && !panel_ready {
        hero.activity = HeroActivity::Preparing;
        return;
    }
    hero.activity = HeroActivity::Repairing;
    hero.elapsed += time.delta_secs() * clock.speed.drama_multiplier();
    if hero.elapsed < hero.duration {
        return;
    }

    // Bill only after the work completes. Walking away or being called
    // elsewhere mid-job creates neither a part expense nor a dispatch.
    if !prepaid {
        field_parts(
            &mut game,
            &mut c,
            fault,
            site.service_strategy.warranty_tier,
        );
        registry.mark_dispatch_costs_recorded(request_id);
    }
    // Freeing a customer's stuck plug does not service the cabinet.
    if fault != FaultType::StuckConnector
        && let Some(hero) = profile.character
    {
        c.last_hero_service = Some(hero);
    }
    completion.finish(
        &mut commands,
        id,
        &mut c,
        Some(site),
        now,
        &mut game,
        &mut registry,
        hero.cost,
    );
    if let Some(part) = spare {
        sites.active_site_mut().unwrap().parts_cart.consume(part);
    }
    hero.guard_only();
}
