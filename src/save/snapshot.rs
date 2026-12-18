//! A checkpoint represents a closed station, ready to build. Transient traffic,
//! rendering, pointer state and Bevy entities never enter persistent storage.
use std::collections::{BTreeSet, HashMap, HashSet};

use super::{AudioBackend, SaveSummary};
use crate::{
    audio::SoundEnabled,
    components::{BelongsToSite, Charger, FaultType, SeveredCable, Ticket, Transformer},
    resources::*,
    returns::ReturnVisits,
    states::day_end::interactions::{MorningRate, advance_morning, clear_session},
    systems::{
        garage::{HeldWork, MorningWork},
        scene::spawn_grid_charger,
    },
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Company {
    pub profile: PlayerProfile,
    pub game: GameState,
    pub clock: GameClock,
    pub sites: MultiSiteManager,
    pub fleet: FleetContractManager,
    pub achievements: AchievementState,
    pub visits: ReturnVisits,
    pub environment: EnvironmentState,
    pub carbon: CarbonCreditMarket,
    pub tutorial: TutorialState,
    pub units: UnitSystem,
    pub audio: Option<bool>,
    pub equipment: Equipment,
}

#[derive(Resource, Debug, Serialize, Deserialize)]
pub(crate) struct Equipment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) held: Option<HeldWork>,
    pub chargers: Vec<(SiteId, Charger)>,
    /// CableDamage also covers ordinary wear. Remember actual cuts by
    /// site and stable charger ID even before a worker accepts the job.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    severed: BTreeSet<(SiteId, String)>,
    pub transformers: Vec<Transformer>,
    pub repairs: Vec<RepairRequest>,
    pub technician: TechnicianState,
    pub tickets: Vec<(Option<SiteId>, Ticket)>,
    pub ticket_number: u32,
    pub assignment: Option<(SiteId, String, HeroAssignment)>,
}

impl Company {
    /// Upgrade a private copy before validating it. Keep the original
    /// generation untouched until the player changes the business.
    pub(super) fn prepare(version: u32, company: &mut Self) -> bool {
        // In KWT1 an operator could reach a closed cabinet and stay there
        // forever with an unpriced request. Enabling pre-opening work must
        // not turn that stale order into a purchase on the player's return.
        // Jobs already bound to a repair request retain their paid parts,
        // accepted price and progress. New hardware uses its serde defaults.
        if version == 1
            && let Some((_, _, actor)) = &mut company.equipment.assignment
            && actor.requested
            && actor.request.is_none()
        {
            actor.guard_only();
        }
        company.valid()
    }

    pub(super) fn capture(world: &mut World, closing: bool) -> Self {
        let mut company = Self {
            profile: world.resource::<PlayerProfile>().clone(),
            game: world.resource::<GameState>().clone(),
            clock: world.resource::<GameClock>().clone(),
            sites: world.resource::<MultiSiteManager>().clone(),
            fleet: world.resource::<FleetContractManager>().clone(),
            achievements: world.resource::<AchievementState>().clone(),
            visits: world.resource::<ReturnVisits>().clone(),
            environment: world.resource::<EnvironmentState>().clone(),
            carbon: world.resource::<CarbonCreditMarket>().clone(),
            tutorial: world.resource::<TutorialState>().clone(),
            units: world.resource::<UnitSystem>().clone(),
            // Older clients still read this field. Current clients use the
            // device preference, so restoring yesterday cannot unmute today.
            audio: world
                .resource::<AudioBackend>()
                .0
                .then(|| world.resource::<SoundEnabled>().0),
            equipment: Equipment::capture(world),
        };
        if closing {
            advance_morning(
                &mut company.clock,
                &mut company.sites,
                &mut company.game,
                &mut company.environment,
                &mut company.fleet,
            );
            for (_, c) in &mut company.equipment.chargers {
                clear_session(c);
            }
            company.equipment.assignment = None;
            company.carbon = world.resource::<MorningRate>().0.clone();
        }
        // No vehicles survive closing. Recovering a snapshot must not leave
        // a busy charger, an occupied bay or a fire waiting on a vanished truck.
        for site in company.sites.owned_sites.values_mut() {
            site.driver_count = 0;
        }
        for transformer in &mut company.equipment.transformers {
            transformer.firetruck_dispatched = false;
        }
        company
    }

    pub(super) fn valid(&self) -> bool {
        let c = &self.clock;
        if !(1..=30).contains(&c.day)
            || !(1..=12).contains(&c.month)
            || !(1..=100_000).contains(&c.year)
            || c.game_time != 0.
            || c.in_service()
            || c.day_ending
            || !self.profile.is_complete()
            || self.game.result.is_ended()
            || !self.game.cash.is_finite()
            || self.game.ledger.current_date != c.ledger_date()
            || self.game.ledger.verify_cash(self.game.cash).is_err()
            || !self.game.ledger.is_balanced()
            || !self.sites.valid_site_ids()
            || self.sites.active_site().is_none()
            || self.sites.owned_sites.len() > SiteArchetype::all_variants().len()
        {
            return false;
        }
        for site in self.sites.owned_sites.values() {
            let grid = &site.grid;
            if !(1..=256).contains(&grid.width)
                || !(1..=256).contains(&grid.height)
                || grid.iter_tiles().count() != (grid.width * grid.height) as usize
                || !grid.is_valid(grid.entry_pos.0, grid.entry_pos.1)
                || !grid.is_valid(grid.exit_pos.0, grid.exit_pos.1)
                || grid.iter_tiles().any(|((x, y), _)| !grid.is_valid(x, y))
                || match site.parts_cart.stop {
                    CartStop::Bay((x, y)) => !grid.is_valid(x, y),
                    CartStop::Parked { point, yaw } => {
                        !yaw.is_finite()
                            || !point.is_finite()
                            || point.x.abs() > 2. * grid.width as f32 + 12.
                            || point.y.abs() > 2. * grid.height as f32 + 12.
                    }
                    _ => false,
                }
            {
                return false;
            }
        }
        if let Some(hold) = &self.equipment.held
            && !hold.valid(
                &self.sites,
                &self.profile,
                &self.equipment.chargers,
                &self.equipment.repairs,
                &self.equipment.technician,
            )
        {
            return false;
        }
        self.fleet.active.iter().all(|contract| {
            contract.def.time_windows.len() == contract.window_spawned.len()
                && !contract.def.vehicle_types.is_empty()
        }) && self.equipment.valid(&self.sites)
    }

    pub(super) fn summary(&self) -> Option<SaveSummary> {
        let site = self.sites.active_site()?;
        let offer = self
            .equipment
            .held
            .as_ref()
            .map(|_| "Garage job on hold. Your worker and parts are waiting in 3D.".to_owned())
            .or_else(|| {
                self.visits
                    .card(site.id)
                    .map(|job| format!("{} · {}", job.title, job.detail))
                    .or_else(|| self.visits.progress(site.id))
                    .or_else(|| {
                        // A player can rent a second property after receiving a job.
                        // Keep their chosen property and point out where the job waits.
                        self.sites
                            .owned_sites_list()
                            .into_iter()
                            .find_map(|(id, other)| {
                                self.visits
                                    .progress(id)
                                    .map(|brief| format!("{}   ·   {brief}", other.name))
                            })
                    })
            });
        Some(SaveSummary {
            company: self.profile.name.clone(),
            operator: self.profile.character?,
            day: self.clock.day,
            month: self.clock.month,
            year: self.clock.year,
            site: site.name.clone(),
            archetype: site.archetype,
            cash: self.game.cash,
            sites: self.sites.owned_sites.len(),
            offer,
        })
    }

    /// Keep the current installation's map catalogue and shared account unlocks.
    /// The ordinary site root system rebuilds the active pathfinding grid next.
    pub(super) fn install(mut self, world: &mut World) {
        if self.profile.player_id.is_none() {
            self.profile
                .player_id
                .clone_from(&world.resource::<PlayerProfile>().player_id);
        }
        self.sites.available_sites =
            std::mem::take(&mut world.resource_mut::<MultiSiteManager>().available_sites);
        for achievement in world.resource::<AchievementState>().snapshot() {
            self.achievements.unlock(achievement);
        }
        world.insert_resource(self.units);
        world.insert_resource(self.profile);
        world.insert_resource(self.clock);
        world.insert_resource(self.game);
        world.insert_resource(self.fleet);
        world.insert_resource(self.visits);
        world.insert_resource(self.achievements);
        world.insert_resource(self.environment);
        world.insert_resource(self.carbon);
        world.insert_resource(self.tutorial);
        world.insert_resource(self.sites);
        world.insert_resource(self.equipment);
        world.insert_resource(BuildState {
            selected_tool: BuildTool::Select,
            ..default()
        });
    }
}

impl Equipment {
    fn capture(world: &mut World) -> Self {
        let mut severed = BTreeSet::new();
        let mut chargers: Vec<_> = world
            .query::<(&BelongsToSite, &Charger, Has<SeveredCable>)>()
            .iter(world)
            .filter(|(b, c, _)| {
                // A same-frame sale and replacement can leave the previous
                // entity visible until sync. Only the new, paid order belongs
                // in the save. Sync will consume it just as it would live.
                c.grid_position.is_some_and(|pad| {
                    world
                        .resource::<MultiSiteManager>()
                        .get_site(b.site_id)
                        .is_some_and(|s| !s.pending_charger_kits.iter().any(|p| p.pad == pad))
                })
            })
            .map(|(b, c, cut)| {
                if cut
                    && matches!(
                        c.current_fault,
                        Some(FaultType::CableDamage | FaultType::CableTheft)
                    )
                {
                    severed.insert((b.site_id, c.id.clone()));
                }
                (b.site_id, c.clone())
            })
            .collect();
        chargers.sort_by_key(|(site, c)| (*site, c.grid_position));
        let mut transformers: Vec<_> = world
            .query::<&Transformer>()
            .iter(world)
            .filter(|t| {
                world
                    .resource::<MultiSiteManager>()
                    .get_site(t.site_id)
                    .is_some()
            })
            .cloned()
            .collect();
        transformers.sort_by_key(|t| (t.site_id, t.grid_pos));
        let mut tickets: Vec<_> = world
            .query::<(Option<&BelongsToSite>, &Ticket)>()
            .iter(world)
            .map(|(b, t)| (b.map(|b| b.site_id), t.clone()))
            .collect();
        tickets.sort_by(|a, b| a.1.id.cmp(&b.1.id));
        let mut repairs: Vec<_> = world
            .resource::<RepairRequestRegistry>()
            .iter()
            .cloned()
            .collect();
        repairs.sort_by_key(|request| request.id.0);
        let actor = world.resource::<HeroAssignment>();
        let assignment = actor
            .target()
            .and_then(|(site, e)| Some((site, world.get::<Charger>(e)?.id.clone(), actor.clone())));
        Self {
            held: world
                .get_resource::<MorningWork>()
                .and_then(|h| h.record.clone()),
            chargers,
            severed,
            transformers,
            repairs,
            tickets,
            assignment,
            technician: world.resource::<TechnicianState>().clone(),
            ticket_number: world.resource::<TicketCounter>().0,
        }
    }

    fn valid(&self, sites: &MultiSiteManager) -> bool {
        // Reconstructing either registry index from ambiguous keys would
        // silently transfer an approval or erase a receipt. Historical jobs
        // can share a bay, and different sites can use the same charger ID.
        let mut requests = HashSet::new();
        let mut active = HashSet::new();
        for r in &self.repairs {
            if !requests.insert(r.id)
                || (r.status.is_open() && !active.insert((r.site_id, &r.charger_id)))
            {
                return false;
            }
        }
        let mut ids = HashSet::new();
        let mut pads = HashSet::new();
        // A queued purchase and an installed cabinet cannot both own a pad.
        // Replaying a duplicate would silently replace the saved hardware.
        for (&id, site) in &sites.owned_sites {
            for p in &site.pending_charger_kits {
                let (x, y) = p.pad;
                if p.kit.wiring.configure(p.model) != p.model
                    || !pads.insert((id, x, y))
                    || site.grid.get_tile(x, y).and_then(|t| t.charger_type) != Some(p.model)
                {
                    return false;
                }
            }
        }
        for (site, c) in &self.chargers {
            let Some((x, y)) = c.grid_position else {
                return false;
            };
            let Some(pad) = sites
                .get_site(*site)
                .and_then(|s| s.grid.get_tile(x, y))
                .and_then(|t| t.charger_type)
            else {
                return false;
            };
            if pad.power_kw() != c.rated_power_kw
                || pad.to_charger_type() != c.charger_type
                || pad.lead_set() != c.lead_set()
                || !c.rack.valid(c.rack_spec().count)
                || c.id.is_empty()
                || c.connectors.engaged.is_some_and(|i| i >= c.lead_count())
                || !ids.insert((*site, &c.id))
                || !pads.insert((*site, x, y))
            {
                return false;
            }
        }
        if self
            .severed
            .iter()
            .any(|(site, id)| !ids.contains(&(*site, id)))
        {
            return false;
        }
        let mut positions = HashSet::new();
        self.transformers.iter().all(|t| {
            positions.insert((t.site_id, t.grid_pos))
                && sites
                    .get_site(t.site_id)
                    .and_then(|s| s.grid.get_transformer_at(t.grid_pos.0, t.grid_pos.1))
                    .is_some_and(|p| p.kva == t.rating_kva)
        })
    }
}

/// Bind requests by (site ID, charger ID). Different properties can both
/// have a chg_01. Each current request must be linked to exactly one cabinet.
pub(crate) fn restore_equipment(
    mut commands: Commands,
    pending: Option<ResMut<Equipment>>,
    mut sites: ResMut<MultiSiteManager>,
    images: Res<Assets<Image>>,
    art: Res<ImageAssets>,
) {
    let Some(mut saved) = pending else { return };
    let held = saved.held.take();
    let severed = std::mem::take(&mut saved.severed);
    let mut manual = None;
    let mut hardware = HashMap::new();
    for (site_id, mut charger) in std::mem::take(&mut saved.chargers) {
        let root = sites
            .get_site(site_id)
            .and_then(|s| s.root_entity)
            .expect("saved sites always receive a root before equipment");
        let id = charger.id.clone();
        let order = held.as_ref().filter(|h| h.owns(site_id, &charger));
        charger.connectors.service = order.is_some();
        charger.isolated = held.as_ref().is_some_and(|h| h.isolated(site_id, &charger));
        // Older checkpoints predate the cart. An accepted job in progress
        // already has its operator and tools on this particular slab.
        let active = saved.assignment.as_ref().is_some_and(|(at, unit, hero)| {
            *at == site_id && *unit == id && hero.requested && !charger.connectors.jammed
        });
        if (active || order.is_some_and(|job| !job.technician()))
            && let Some(pad) = charger.grid_position
            && let Some(site) = sites.get_site_mut(site_id)
            && site.parts_cart.initial()
        {
            site.parts_cart.stop = CartStop::Bay(pad);
        }
        let (x, y) = charger.grid_position.expect("validated charger position");
        let model = sites
            .get_site(site_id)
            .and_then(|s| s.grid.get_tile(x, y))
            .and_then(|t| t.charger_type)
            .expect("validated installation");
        let e = spawn_grid_charger(
            &mut commands,
            Some((&art, &images)),
            kwt_engine::equipment::SiteInstallation { site_id, root },
            model,
            charger,
        );
        if order.is_some_and(|job| job.technician()) {
            manual = Some(e);
        }
        let key = (site_id, id);
        // Older checkpoints kept the marker only on a suspended job.
        if severed.contains(&key) || order.is_some_and(|job| job.cut) {
            commands.entity(e).insert(SeveredCable);
        }
        hardware.insert(key, e);
    }
    for transformer in saved.transformers.drain(..) {
        if let Some(site) = sites.get_site_mut(transformer.site_id)
            && let Some(root) = site.root_entity
        {
            kwt_engine::equipment::SiteInstallation {
                site_id: site.id,
                root,
            }
            .spawn_transformer(&mut commands, &mut site.grid, transformer);
        }
    }
    for (site, ticket) in saved.tickets.drain(..) {
        let mut row = commands.spawn(ticket);
        if let Some(site) = site {
            row.insert(BelongsToSite::new(site));
        }
    }
    commands.insert_resource(TicketCounter(saved.ticket_number));
    let mut requests = RepairRequestRegistry::default();
    for mut request in saved.repairs.drain(..) {
        if let Some(id) = hardware.get(&(request.site_id, request.charger_id.clone())) {
            request.charger_entity = *id;
        } else if request.status.is_open() {
            // A sale may invalidate a dispatch in the frame the user saves.
            request.status = RepairRequestStatus::Cancelled;
            request.resolution = Some(RepairResolution::Cancelled);
        }
        requests.restore(request);
    }
    let mut tech = saved.technician.clone();
    tech.manual = manual;
    let target = |id: &RepairRequestId| {
        requests
            .get(*id)
            .filter(|r| r.status.is_open())
            .map(|r| r.charger_entity)
    };
    match &mut tech.mode {
        TechnicianMode::EnRoute {
            request_id,
            charger_entity,
            ..
        }
        | TechnicianMode::WaitingAtSite {
            request_id,
            charger_entity,
            ..
        }
        | TechnicianMode::WalkingOnSite {
            request_id,
            charger_entity,
            ..
        }
        | TechnicianMode::Repairing {
            request_id,
            charger_entity,
            ..
        } => {
            if let Some(id) = target(request_id) {
                *charger_entity = id;
            } else {
                tech.set_idle();
            }
        }
        _ => {}
    }
    tech.dispatch_queue.retain_mut(|job| {
        if let Some(id) = target(&job.request_id) {
            job.charger_entity = id;
            true
        } else {
            false
        }
    });
    if let Some((site, id, mut actor)) = saved.assignment.take()
        && let Some(entity) = hardware.get(&(site, id))
    {
        actor.reattach(site, *entity);
        commands.insert_resource(actor);
    }
    commands.insert_resource(tech);
    commands.insert_resource(requests);
    if held.is_some() {
        commands.insert_resource(MorningWork {
            record: held,
            leave: false,
        });
    }
    commands.remove_resource::<Equipment>();
}
