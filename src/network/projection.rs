//! Reconcile the selected site into the same roots, cabinets and vehicles
//! the game renders in solo play. Entity ids are local to this instance.
use super::{Plan, Session, Site};
use crate::{components::*, resources::*};
use bevy::prelude::*;
use kwt_engine::equipment::SiteInstallation;
use kwt_server::{Layout, Outlet, Visit};
use std::collections::BTreeMap;

#[derive(Component)]
pub struct Cabinet(pub usize);

#[derive(Component)]
pub struct NetworkVehicle {
    /// Appearance must survive a reconnect that changes all Bevy entity ids.
    pub appearance: u32,
}

#[derive(Resource)]
pub struct Displayed(pub Site);

#[derive(Default)]
pub(super) struct Projection {
    installation: Option<(SiteInstallation, Layout)>,
    generation: u64,
    revision: u64,
    chargers: Vec<Entity>,
    drivers: BTreeMap<String, Entity>,
}

pub(super) fn validate(s: &Site, plan: &Plan) -> Result<(), &'static str> {
    if !s.weather.temperature_f.is_finite() {
        return Err("invalid site weather");
    }
    if s.layout_revision != plan.revision
        || s.limit != plan.capacity
        || (s.installation == 0) != s.lot.is_none()
        || s.incidents.len() != s.outlets.len()
    {
        return Err("incompatible layout");
    }
    let grid = s.lot.as_ref().unwrap_or(&plan.grid);
    let p = &s.property;
    if grid.width != plan.grid.width
        || grid.height != plan.grid.height
        || grid.entry_pos != plan.grid.entry_pos
        || grid.exit_pos != plan.grid.exit_pos
        || grid
            .iter_tiles()
            .filter(|(_, t)| t.content == TileContent::ChargerPad && t.charger_type.is_some())
            .count()
            != s.outlets.len()
        || (s.lot.is_none()
            && !s
                .outlets
                .iter()
                .map(|o| o.pad)
                .eq(plan.units.iter().map(|u| u.0)))
        || p.rack_offers.len() != s.outlets.len()
        || p.return_visits.len() > s.incidents.len()
        || p.return_visits
            .iter()
            .any(|v| v.estimated_cents < 0 || !s.incidents.contains(&Some(v.incident)))
        || p.prepaid_parts.len() > s.incidents.len()
        || p.prepaid_parts
            .iter()
            .any(|&id| !s.incidents.contains(&Some(id)))
        || !p.power_history.valid()
        || !p.hero.position.is_finite()
        || !p.hero.yaw.is_finite()
        || !p.hero.metres.is_finite()
        || (s.tick > 0 && p.cabinets.len() != s.outlets.len())
        || p.cabinets
            .iter()
            .zip(&s.outlets)
            .any(|(c, o)| c.grid_position != Some(o.pad))
        || p.transformers.iter().any(|t| {
            t.site_id.0 != s.id
                || grid
                    .get_transformer_at(t.grid_pos.0, t.grid_pos.1)
                    .is_none()
        })
    {
        return Err("incompatible equipment");
    }
    let mut pads = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for o in &s.outlets {
        if o.charger_id.location.0 != s.id
            || o.charger_id.serial == 0
            || !ids.insert(o.charger_id)
            || o.contact.is_some() != o.engaged.is_some()
            || o.paused_session.is_some_and(|session| {
                !o.charging || o.contact.as_ref().and_then(|c| c.session) != Some(session)
            })
            || o.contact.as_ref().is_some_and(|c| {
                Some(c.attempt.connector) != o.engaged.and_then(|i| o.connector_id(i))
                    || c.attempt.number != o.attempt
                    || !s.visits.contains_key(&c.visit)
                    || c.session.is_some_and(|id| id.charger != o.charger_id)
                    || (o.charging && c.session.is_none())
            })
        {
            return Err("invalid charger or contact identity");
        }
        let pad = o.pad;
        if !pads.insert(pad) {
            return Err("duplicate cabinet");
        }
        let model = grid
            .get_tile(pad.0, pad.1)
            .and_then(|t| t.charger_type)
            .ok_or("missing cabinet")?;
        if !o.valid_supply(s.main_breaker_open, s.tick)
            || o.rating != model.power_kw()
            || !o.kw.is_finite()
            || o.leads.len() != model.lead_set().count()
            || o.engaged.is_some_and(|i| i >= o.leads.len())
            || o.leads
                .iter()
                .enumerate()
                .any(|(i, lead)| model.lead_set().standard(i) != *lead)
        {
            return Err("invalid cabinet or connector");
        }
    }
    if s.visits.values().any(|v| {
        !Vec2::from_array(v.position).is_finite()
            || !v.heading.is_finite()
            || v.outlet.is_some_and(|i| i >= s.outlets.len())
            || v.outlet.map(|i| s.outlets[i].charger_id) != v.charger_id
    }) || s
        .people
        .values()
        .any(|p| !p.position.is_finite() || !p.heading.is_finite() || !p.metres.is_finite())
        || s.technician.position.is_some_and(|p| !p.is_finite())
        || s.technician
            .remaining
            .is_some_and(|t| !t.is_finite() || t < 0.)
    {
        return Err("invalid actor or outlet");
    }
    Ok(())
}

fn read_outlet(c: &mut Charger, s: &Site, index: usize) {
    if let Some(actual) = s.property.cabinets.get(index) {
        c.clone_from(actual);
    }
    let o = &s.outlets[index];
    c.is_charging = o.charging;
    c.is_disabled = o.disabled;
    c.isolated = o.isolated;
    c.current_power_kw = o.kw;
    c.requested_power_kw = o.requested_kw;
    c.flow.output_kw = o.kw;
    c.profile_kw = o.limit;
    c.total_revenue = o.revenue;
    let p = &s.property;
    c.link = p.radio.link(Some(o.pad));
    c.last_hero_service = p
        .hero
        .has_serviced(o.charger_id.serial)
        .then_some(p.hero.kind);
    c.current_fault = o.active_fault;
    c.fault_discovered = o.fault_reported;
    c.fault_is_detected = o.fault_reported;
    c.connectors.engaged = o.engaged;
    c.connectors.jammed = o.jammed;
    c.connectors.finish = o.finish;
}

// Only project evidence attached to this visit. A waiting driver can
// already have the same outlet assigned as the driver still plugged in.
fn visit_mood(phase: MovementPhase, v: &Visit, charging: Option<&Outlet>) -> DriverMood {
    use crate::systems::emotion::{charging_reaction, driver_mood};
    match phase {
        MovementPhase::DepartingAngry => DriverMood::Angry,
        MovementPhase::DepartingHappy if v.kwh > 0. => DriverMood::Happy,
        _ if v.stage == "stuck" => DriverMood::Impatient,
        _ if v.target_kwh > 0. && v.kwh >= v.target_kwh => DriverMood::Happy,
        _ => match charging {
            Some(o) if o.kw > 0. => {
                let progress = if v.target_kwh > 0. {
                    v.kwh / v.target_kwh
                } else {
                    0.
                };
                driver_mood(charging_reaction(progress, Some((o.kw, o.requested_kw))).0)
            }
            Some(o) if o.requested_kw > 0. => DriverMood::Impatient,
            _ => DriverMood::Neutral,
        },
    }
}

impl Projection {
    fn lot(plan: &Plan, s: &Site) -> SiteState {
        let id = SiteId(s.id);
        let kind = if s.layout.parking_lot() {
            SiteArchetype::ParkingLot
        } else {
            SiteArchetype::GasStation
        };
        let mut state = SiteState::new(
            id,
            kind,
            s.name.clone(),
            plan.capacity,
            plan.template.popularity,
            plan.template.challenge_level,
            plan.template.grid_size.into(),
        );
        state.grid = s.lot.as_ref().unwrap_or(&plan.grid).clone();
        state.supply = SiteSupply::AcAndDc;
        state.charger_count = s.outlets.len();
        state
    }

    fn enter(
        &mut self,
        commands: &mut Commands,
        sites: &mut MultiSiteManager,
        plan: &Plan,
        s: &Site,
    ) -> SiteInstallation {
        if let Some((old, _)) = self.installation.take() {
            commands.entity(old.root).try_despawn();
            sites.owned_sites.remove(&old.site_id);
        }
        self.chargers.clear();
        self.drivers.clear();
        let id = SiteId(s.id);
        let mut state = Self::lot(plan, s);
        let site = SiteInstallation::spawn(commands, id, state.world_offset());
        state.root_entity = Some(site.root);
        commands.entity(site.root).insert(Visibility::Inherited);
        for (i, o) in s.outlets.iter().enumerate() {
            let pad = o.pad;
            let model = state
                .grid
                .get_tile(pad.0, pad.1)
                .and_then(|t| t.charger_type)
                .expect("validated cabinet");
            let mut c = Charger::from_pad(pad, model, o.charger_id.serial);
            read_outlet(&mut c, s, i);
            let entity = site.spawn_charger(commands, model, c);
            commands
                .entity(entity)
                .insert((Cabinet(i), Visibility::Inherited));
            self.chargers.push(entity);
        }
        if !s.property.transformers.is_empty() {
            for bank in &s.property.transformers {
                site.spawn_transformer(commands, &mut state.grid, bank.clone());
            }
        } else {
            site.reconcile_transformers(commands, &mut state.grid, []);
        }
        self.revision = s.installation;
        self.installation = Some((site, s.layout));
        sites.owned_sites.insert(id, state);
        sites.viewed_site_id = Some(id);
        site
    }

    fn vehicle(
        &mut self,
        commands: &mut Commands,
        site: SiteInstallation,
        name: &str,
        v: &Visit,
        s: &Site,
    ) {
        let id = *self.drivers.entry(name.to_owned()).or_insert_with(|| {
            commands
                .spawn((
                    ChildOf(site.root),
                    BelongsToSite::new(site.site_id),
                    NetworkVehicle {
                        appearance: crc32fast::hash(name.as_bytes()),
                    },
                    Visibility::Inherited,
                ))
                .id()
        });
        let assigned_charger = v.outlet.map(|i| self.chargers[i]);
        let charging = v.outlet.map(|i| &s.outlets[i]).filter(|o| {
            o.charging
                && o.contact
                    .as_ref()
                    .is_some_and(|contact| contact.visit == name)
        });
        let state = match v.stage.as_str() {
            "drive" => DriverState::Arriving,
            "queue" => DriverState::Queued,
            "depart" => DriverState::Leaving,
            _ if charging.is_some() => DriverState::Charging,
            _ => DriverState::WaitingForCharger,
        };
        let phase = match v.movement.as_str() {
            "Parked" => MovementPhase::Parked,
            "DepartingHappy" => MovementPhase::DepartingHappy,
            "DepartingAngry" => MovementPhase::DepartingAngry,
            _ => MovementPhase::Arriving,
        };
        let mut entity = commands.entity(id);
        entity.insert((
            Driver {
                id: name.to_owned(),
                vehicle_type: v.vehicle,
                vehicle_name: v.model.clone(),
                arrival_soc: v.arrival_soc,
                inlet: v.inlet,
                mood: visit_mood(phase, v, charging),
                charge_received_kwh: v.kwh,
                charge_needed_kwh: v.target_kwh,
                assigned_charger,
                assigned_bay: v.bay,
                state,
                ..default()
            },
            VehicleMovement {
                phase,
                target_rotation: v.heading,
                rolling_speed: v.speed,
                ..default()
            },
            Transform::from_translation(Vec2::from_array(v.position).extend(1.))
                .with_rotation(Quat::from_rotation_z(v.heading)),
        ));
        let phase = match v.stage.as_str() {
            "seated" => Some(PlugPhase::Seated),
            "stuck" => Some(PlugPhase::Stuck),
            "retrieve" | "extract" | "return_lead" | "dock" | "walk_back" | "board" => {
                Some(PlugPhase::Returning)
            }
            "parked" | "approach" | "lift" | "carry" | "open_cover" | "insert" | "check" => {
                Some(PlugPhase::Fitting)
            }
            _ => None,
        };
        if let (Some(charger), Some(phase)) = (assigned_charger, phase) {
            entity.insert(ConnectorOperation { charger, phase });
        } else {
            entity.remove::<ConnectorOperation>();
        }
    }
}

pub(super) fn sync(
    mut commands: Commands,
    mut session: ResMut<Session>,
    mut projection: Local<Projection>,
    mut sites: ResMut<MultiSiteManager>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut clock: ResMut<GameClock>,
    mut game: ResMut<GameState>,
    mut build: ResMut<BuildState>,
    mut chargers: Query<(&Cabinet, &mut Charger)>,
    mut transformers: Query<&mut Transformer>,
    mut hero: Option<ResMut<HeroAssignment>>,
    mut profile: Option<ResMut<PlayerProfile>>,
    mut achievements: Option<ResMut<AchievementState>>,
    mut crew: Option<ResMut<TechnicianState>>,
    mut environment: Option<ResMut<EnvironmentState>>,
) {
    if !session.dirty {
        return;
    }
    session.dirty = false;
    let (Some(s), Some(frame)) = (session.sample(), session.displayed_frame()) else {
        return;
    };
    let site = if let Some((installed, layout)) = projection.installation
        && projection.generation == session.generation()
        && projection.revision == s.installation
        && installed.site_id.0 == s.id
        && layout == s.layout
    {
        for (cabinet, mut c) in &mut chargers {
            read_outlet(&mut c, &s, cabinet.0);
        }
        let property = &s.property;
        for mut t in &mut transformers {
            if let Some(current) = property
                .transformers
                .iter()
                .find(|b| b.grid_pos == t.grid_pos && b.site_id == t.site_id)
            {
                t.clone_from(current);
            }
        }
        installed
    } else {
        let Some((_, plan)) = session.plans.iter().find(|(layout, _)| *layout == s.layout) else {
            return;
        };
        projection.generation = session.generation();
        let installed = projection.enter(&mut commands, &mut sites, plan, &s);
        sites.owned_sites.retain(|id, _| id.0 == s.id);
        for other in frame.sites.iter().filter(|other| other.id != s.id) {
            if let Some((_, source)) = session
                .plans
                .iter()
                .find(|(layout, _)| *layout == other.layout)
            {
                sites
                    .owned_sites
                    .insert(SiteId(other.id), Projection::lot(source, other));
            }
        }
        selected.0 = None;
        installed
    };
    if let Some(tech) = crew.as_deref_mut() {
        project_service(tech, frame, s.id, &projection.chargers);
    }
    // The reporting day advances at UTC midnight, including while viewing
    // a site on another date. The clock face always shows that site's time.
    clock.set_reporting_day(
        frame.clock.utc_day.try_into().unwrap_or(u32::MAX),
        frame.clock.utc.date_naive(),
    );
    game.clone_from(&frame.company.game);
    if let Some(awards) = achievements.as_mut() {
        awards.clone_from(&frame.company.achievements);
    }
    build.is_open = true;
    // No time system is installed in connected mode. This speed only
    // controls presentation, including walking and cable animation.
    clock.speed = if session.connected() {
        GameSpeed::RealTime
    } else {
        GameSpeed::Paused
    };
    clock.game_time = s.local_seconds;
    if let Some(environment) = environment.as_mut()
        && environment.weather != s.weather
    {
        environment.weather = s.weather;
    }
    clock.real_time = s.local_seconds;
    clock.total_real_time = (s.tick as f64 / kwt_server::HZ as f64) as f32;
    clock.total_game_time = clock.total_real_time;
    // Portfolio totals and readings must stay live even on a different lot.
    // Only the selected site gets local actor and equipment entities.
    for other in frame.sites.iter().filter(|other| other.id != s.id) {
        if let Some(lot) = sites.get_site_mut(SiteId(other.id)) {
            project_readings(lot, other);
        }
    }
    if let Some(current) = sites.owned_sites.get_mut(&site.site_id) {
        project_readings(current, &s);
        let p = &s.property;
        if let Some(profile) = profile.as_mut() {
            profile.character = Some(p.hero.kind);
            profile.name = p.hero.kind.display_name().to_owned();
        }
        if let Some(assignment) = hero.as_mut() {
            assignment.clone_from(&p.hero.assignment);
            if assignment.activity != HeroActivity::Idle
                && let Some(i) = s.outlets.iter().position(|o| Some(o.pad) == p.hero.pad)
            {
                assignment.reattach(site.site_id, projection.chargers[i]);
            }
        }
    }
    projection.drivers.retain(|key, entity| {
        if s.visits.contains_key(key) {
            return true;
        }
        commands.entity(*entity).try_despawn();
        false
    });
    for (name, v) in &s.visits {
        projection.vehicle(&mut commands, site, name, v, &s);
    }
    commands.insert_resource(Displayed(s));
}

fn project_readings(current: &mut SiteState, s: &Site) {
    current.charger_count = s.outlets.len();
    let p = &s.property;
    // The starter lot has no serialized grid. A failure can also occur
    // between refits, without changing the installation revision.
    for bank in &p.transformers {
        if bank.on_fire || bank.destroyed {
            current.grid.record_transformer_failure(bank.grid_pos);
        }
    }
    current.supply =
        kwt_engine::dispatch::Service::from(&*current).supply(current.id, p.transformers.iter());
    current.supply_limit = if current.supply.energized() {
        SupplyLimit::None
    } else {
        SupplyLimit::Shutdown
    };
    current.site_upgrades.clone_from(&p.upgrades);
    current.service_strategy.clone_from(&p.strategy);
    current.demand_state.traffic = p.traffic;
    current
        .demand_state
        .connectors
        .clone_from(&p.connector_demand);
    current.rf_environment.clone_from(&p.radio);
    current.solar_state.clone_from(&p.solar);
    current.bess_state.clone_from(&p.battery);
    current.utility_meter.clone_from(&p.meter);
    current.power_history.clone_from(&p.power_history);
    current.grid_events.clone_from(&p.grid_events);
    current.site_energy_config.clone_from(&p.tariff);
    current.charger_utilization = p.utilization;
    current.total_revenue = p.revenue;
    current.sessions_today = p.sessions_today;
    current.parts_cart = p.cart;
    [
        current.pending_maintenance,
        current.pending_amenity,
        current.pending_warranty,
    ] = p.costs;
    current.driver_count = s.visits.len();
    current.service_strategy.pricing.flat.price_kwh = s.price;
    current.grid_import = s.grid;
    current.phase_loads = s.phases.clone();
    current.voltage_state = s.voltage.clone();
    current.total_sessions = s.sessions.min(i32::MAX as u64) as i32;
    current.energy_delivered_kwh_today = s.energy.vehicle as f32;
    current.utility_meter.energy = s.energy;
}

/// The regular Operations panel, inspector, hero and bay markers all read
/// TechnicianState. Only the viewed installation has local entity handles.
fn project_service(
    tech: &mut TechnicianState,
    frame: &super::Snapshot,
    viewed: u32,
    cabinets: &[Entity],
) {
    use kwt_server::{HZ, operations::Status};
    let seconds = |ticks: u64| ticks as f32 / HZ as f32;
    let calendar = &frame.calendar;
    tech.mode = TechnicianMode::Idle;
    tech.current_site_id = calendar.location.map(SiteId);
    tech.manual = None;
    tech.dispatch_queue.clear();
    for job in calendar.orders.values() {
        if !matches!(
            job.status,
            Status::Approved | Status::Travelling | Status::OnSite
        ) {
            continue;
        }
        let Some(s) = frame.sites.iter().find(|s| s.id == job.site) else {
            continue;
        };
        let Some(outlet) = s.outlets.get(job.outlet) else {
            continue;
        };
        let request_id = RepairRequestId(job.incident);
        let site_id = SiteId(job.site);
        let charger_entity = if viewed == job.site {
            cabinets
                .get(job.outlet)
                .copied()
                .unwrap_or(Entity::PLACEHOLDER)
        } else {
            Entity::PLACEHOLDER
        };
        if job.status == Status::Approved {
            tech.dispatch_queue.push_back(QueuedDispatch {
                request_id,
                site_id,
                charger_entity,
                charger_id: s
                    .property
                    .cabinets
                    .get(job.outlet)
                    .map_or_else(|| outlet.charger_id.serial.to_string(), |c| c.id.clone()),
            });
            continue;
        }
        if calendar.active.as_ref() != Some(&job.id) {
            continue;
        }
        if job.status == Status::Travelling {
            let eta = job.eta.unwrap_or(frame.tick);
            tech.mode = TechnicianMode::EnRoute {
                request_id,
                site_id,
                charger_entity,
                travel_remaining: seconds(eta.saturating_sub(frame.tick)),
                travel_total: seconds(eta.saturating_sub(job.filed)),
                repair_remaining: seconds(job.work),
            };
            continue;
        }
        tech.current_site_id = Some(site_id);
        let repair_remaining = s.technician.remaining.unwrap_or_else(|| seconds(job.work));
        tech.mode = match s.technician.state {
            TechStatus::LeavingSite => TechnicianMode::LeavingSite { site_id },
            TechStatus::Repairing => TechnicianMode::Repairing {
                request_id,
                site_id,
                charger_entity,
                repair_remaining,
            },
            TechStatus::WalkingOnSite => TechnicianMode::WalkingOnSite {
                request_id,
                site_id,
                charger_entity,
                repair_remaining,
            },
            _ => TechnicianMode::WaitingAtSite {
                request_id,
                site_id,
                charger_entity,
                repair_remaining,
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_moods_use_the_visit_and_delivered_power_without_a_local_timer() {
        use DriverMood::*;
        use MovementPhase::*;
        let mut visit = Visit {
            target_kwh: 20.,
            kwh: 10.,
            ..default()
        };
        assert_eq!(visit_mood(Parked, &visit, None), Neutral);
        let mut outlet = Outlet::default();
        outlet.kw = 60.;
        outlet.requested_kw = 100.;
        assert_eq!(visit_mood(Parked, &visit, Some(&outlet)), Happy);
        outlet.kw = 35.;
        assert_eq!(visit_mood(Parked, &visit, Some(&outlet)), Impatient);
        outlet.kw = 0.;
        assert_eq!(visit_mood(Parked, &visit, Some(&outlet)), Impatient);
        visit.kwh = visit.target_kwh;
        assert_eq!(visit_mood(Parked, &visit, None), Happy);
        visit.stage = "stuck".into();
        assert_eq!(visit_mood(Parked, &visit, None), Impatient);
        assert_eq!(visit_mood(DepartingAngry, &visit, None), Angry);
        assert_eq!(visit_mood(DepartingHappy, &visit, None), Happy);
        assert_eq!(visit_mood(DepartingHappy, &Visit::default(), None), Neutral);
    }
}
