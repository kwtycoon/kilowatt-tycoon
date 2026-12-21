//! One explicit on-site hardware job. Technicians and operators share
//! request identity, parts accounting, hardware reset and completion events.
use super::*;
use crate::components::{FaultType, SeveredCable};
use crate::resources::{HeroAssignment, SiteState};

pub(crate) use super::service::work;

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
        let recovery = site.map_or(1., |s| {
            s.site_upgrades.oem_tier.reliability_recovery_multiplier()
        });
        registry.complete_fault(id, c, now, recovery);
        self.notify(commands, id, &c.id, game, cost);
    }

    pub(super) fn notify(
        &mut self,
        commands: &mut Commands,
        id: Entity,
        charger_id: &str,
        game: &mut GameState,
        cost: f32,
    ) {
        game.record_reputation(crate::resources::ReputationSource::Repair);
        commands.entity(id).try_remove::<SeveredCable>();
        self.repairs.write(RepairCompleteEvent {
            charger_entity: id,
            charger_id: charger_id.to_owned(),
            repair_cost: cost,
        });
        self.resolved.write(ChargerFaultResolvedEvent {
            charger_entity: id,
            charger_id: charger_id.to_owned(),
        });
    }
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
    let operation = handlers
        .iter()
        .find(|(_, op)| op.charger == id)
        .map(|(d, op)| (d, op.phase));
    let now = clock.total_game_time;
    let Some((fault, spare)) = work(
        &mut hero,
        site,
        &mut game,
        &profile,
        &mut c,
        &tech,
        &mut registry,
        operation,
        contact.as_deref(),
        now,
        time.delta_secs() * clock.speed.drama_multiplier(),
    ) else {
        return;
    };
    if !fault.requires_technician() {
        // A power cycle at the cabinet. It is not a repair.
        let recovery = site
            .site_upgrades
            .oem_tier
            .reliability_recovery_multiplier();
        c.restart_on_site(now, recovery);
        completion.notify(&mut commands, id, &c.id, &mut game, 0.);
        hero.guard_only();
        return;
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
