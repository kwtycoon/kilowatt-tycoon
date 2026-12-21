//! Company accounting, service policy and on-site work shared by both hosts.
use crate::resources::{
    GameState, HeroActivity, HeroAssignment, PlayerProfile, RepairRequestSource, SiteState, Spare,
    TechnicianState,
};
use bevy::prelude::*;
use kwt_engine::{
    charger::FaultType,
    faults::VISIBLE_RESTART_SECS,
    handling::PlugPhase,
    technician::{Expense, RepairLedger, RepairPolicy, field_parts},
};

impl RepairLedger for GameState {
    fn dispatched(&mut self) {
        self.record_dispatch();
    }
    fn expense(&mut self, kind: Expense, gross: f32, recovery: f32) {
        match kind {
            Expense::Parts => self.add_repair_parts(gross),
            Expense::Labour => self.add_repair_labor(gross),
            Expense::Theft => self.add_cable_theft_cost(gross),
        }
        if recovery > 0. {
            self.add_warranty_recovery(recovery);
        }
    }
}

pub fn policy(site: Option<&crate::resources::SiteState>, profile: &PlayerProfile) -> RepairPolicy {
    let operator_time = match profile.active_perk() {
        Some(crate::resources::CharacterPerk::EfficiencyFreak {
            downtime_multiplier,
        }) => downtime_multiplier,
        _ => 1.,
    };
    match site {
        Some(s) => RepairPolicy {
            fixed_duration_secs: None,
            operator_time,
            equipment_time: s.site_upgrades.repair_time_multiplier(),
            warranty: s.service_strategy.warranty_tier,
            recovery: s.site_upgrades.oem_tier.reliability_recovery_multiplier(),
            auto_dispatch: s.site_upgrades.oem_tier.has_auto_dispatch(),
            failure_chance: s.service_strategy.repair_failure_chance(),
        },
        None => RepairPolicy {
            operator_time,
            ..default()
        },
    }
}

/// Total seconds of work used by both dispatch and the station's repair display.
pub fn repair_duration(
    fault_type: crate::components::FaultType,
    site: Option<&crate::resources::SiteState>,
    profile: &crate::resources::PlayerProfile,
) -> f32 {
    work_duration(fault_type.repair_duration_secs(), site, profile)
}

pub fn work_duration(
    base_repair: f32,
    site: Option<&crate::resources::SiteState>,
    profile: &crate::resources::PlayerProfile,
) -> f32 {
    policy(site, profile).duration(base_repair)
}

/// Time in seconds at normal game speed. Solo jobs take a visible few
/// seconds, with the same relative duration, operator and O&M bonuses.
fn duration(fault: FaultType, site: &SiteState, profile: &crate::resources::PlayerProfile) -> f32 {
    repair_duration(fault, Some(site), profile) / 240.
}

/// Authorize and advance exactly one job against the live repair registry.
/// The caller owns contact, presentation and the completion notification.
#[allow(clippy::too_many_arguments)]
pub fn work<O, R: kwt_engine::technician::LabourRate>(
    hero: &mut HeroAssignment,
    site: &SiteState,
    game: &mut GameState,
    profile: &PlayerProfile,
    c: &mut kwt_engine::charger::Charger<O>,
    tech: &TechnicianState,
    registry: &mut kwt_engine::technician::RepairRequestRegistry<R>,
    operation: Option<(Entity, PlugPhase)>,
    contact: Option<&crate::resources::ServiceContact>,
    now: f32,
    seconds: f32,
) -> Option<(FaultType, Option<Spare>)> {
    let (site_id, id) = hero.target()?;
    // Dispatch wins races with a DIY order. Guarding the bay cannot
    // authorize purchases, touch the equipment or accelerate a paid job.
    if c.connectors.callout.is_some() || tech.is_charger_queued(id) {
        if hero.requested || hero.activity != HeroActivity::Guarding {
            hero.guard_only();
        }
        return None;
    }
    let busy = c.customer_blocks_work(operation.map(|(_, phase)| phase));
    let panel_ready = contact.is_none_or(|a| a.at_panel(site_id, id));
    if let Some(fault) = c.current_fault.filter(|f| !f.requires_technician()) {
        return restart(hero, c, fault, busy, panel_ready, seconds);
    }
    let Some(fault) = c.current_fault.filter(FaultType::requires_technician) else {
        if hero.requested || hero.activity != HeroActivity::Guarding {
            hero.guard_only();
        }
        return None;
    };
    // Time spent on a restart is not progress on a repair.
    if hero
        .fault
        .is_some_and(|f| f != (fault, c.fault_occurred_at))
    {
        hero.guard_only();
        return None;
    }
    // An operator already posted here can respond to a raised hand. There
    // is no parts approval, and this grant expires with this occurrence.
    if fault == FaultType::StuckConnector {
        hero.requested = true;
    }
    // A repair order belongs to one occurrence. A replacement fault or a
    // closed request must never inherit progress or spending approval.
    let request = registry.active_for_charger(id);
    if hero.request.is_some()
        && (hero.request != request.map(|r| r.id)
            || hero.fault != Some((fault, c.fault_occurred_at)))
    {
        hero.guard_only();
        return None;
    }
    if !hero.requested {
        if hero.activity != HeroActivity::Guarding
            && (hero.activity != HeroActivity::NeedsFunds
                || game.ledger.shortfall(hero.cost).is_none())
        {
            hero.guard_only();
        }
        return None;
    }
    // Arrival at a charger alone never supplies parts. Recheck every tick
    // so moving the cart mid-job cannot transfer an approval or a charge.
    let spare = Spare::for_fault(fault);
    if spare.is_some_and(|part| !site.parts_cart.at(c.grid_position) || !site.parts_cart.has(part))
    {
        hero.guard_only();
        return None;
    }
    let request_id = match request {
        Some(r) if r.matches_charger(c, site_id) => r.id,
        Some(_) => {
            hero.guard_only();
            return None;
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
        HeroAssignment::quote(site, c).unwrap()
    };
    // A warranty downgrade cannot turn free, authorized work into a bill.
    if hero.request.is_some() && price > hero.cost {
        hero.guard_only();
        return None;
    }
    hero.request = Some(request_id);
    hero.fault = Some((fault, c.fault_occurred_at));
    hero.cost = price;
    hero.duration = duration(fault, site, profile);
    let reaching = fault == FaultType::StuckConnector
        && operation.is_some_and(|(driver, _)| {
            contact
                .as_ref()
                .is_some_and(|a| !a.permits(site_id, id, driver, false))
        });
    if busy || reaching {
        hero.activity = HeroActivity::Waiting;
        return None;
    }
    if game.ledger.shortfall(hero.cost).is_some() {
        hero.activity = HeroActivity::NeedsFunds;
        hero.requested = false;
        return None;
    }
    if fault != FaultType::StuckConnector && !panel_ready {
        hero.activity = HeroActivity::Preparing;
        return None;
    }
    hero.activity = HeroActivity::Repairing;
    hero.elapsed += seconds;
    if hero.elapsed < hero.duration {
        return None;
    }

    // Bill only after the work completes. Walking away or being called
    // elsewhere mid-job creates neither a part expense nor a dispatch.
    if !prepaid {
        field_parts(game, c, fault, site.service_strategy.warranty_tier);
        registry.mark_dispatch_costs_recorded(request_id);
    }
    Some((fault, spare))
}

/// Power-cycle the cabinet for a software fault. It is free, needs no
/// network and always works. The caller clears the fault when it is done.
fn restart<O>(
    hero: &mut HeroAssignment,
    c: &kwt_engine::charger::Charger<O>,
    fault: FaultType,
    busy: bool,
    panel_ready: bool,
    seconds: f32,
) -> Option<(FaultType, Option<Spare>)> {
    let occurrence = (fault, c.fault_occurred_at);
    if !hero.requested || hero.request.is_some() || hero.fault.is_some_and(|f| f != occurrence) {
        if hero.requested || hero.activity != HeroActivity::Guarding {
            hero.guard_only();
        }
        return None;
    }
    hero.fault = Some(occurrence);
    hero.cost = 0.;
    hero.duration = VISIBLE_RESTART_SECS;
    if busy {
        hero.activity = HeroActivity::Waiting;
        return None;
    }
    if !panel_ready {
        hero.activity = HeroActivity::Preparing;
        return None;
    }
    hero.activity = HeroActivity::Repairing;
    hero.elapsed += seconds;
    (hero.elapsed >= hero.duration).then_some((fault, None))
}
