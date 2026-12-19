//! Reconcile the selected site into the same roots, cabinets and vehicles
//! the game renders in solo play. Entity ids are local to this instance.
use super::{Plan, Session, Site};
use crate::{components::*, resources::*};
use bevy::prelude::*;
use kwt_engine::equipment::SiteInstallation;
use kwt_server::{Layout, Visit};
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
    if s.layout_revision != plan.revision
        || s.limit != plan.capacity
        || (s.installation == 0) != s.lot.is_none()
        || s.incidents.len() != s.outlets.len()
    {
        return Err("incompatible layout");
    }
    let grid = s.lot.as_ref().unwrap_or(&plan.grid);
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
        || s.property.as_ref().is_some_and(|p| {
            !p.hero.position.is_finite()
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
        if o.rating != model.power_kw()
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
    {
        return Err("invalid actor or outlet");
    }
    Ok(())
}

fn read_outlet(c: &mut Charger, s: &Site, index: usize) {
    if let Some(actual) = s.property.as_ref().and_then(|p| p.cabinets.get(index)) {
        c.clone_from(actual);
    }
    let o = &s.outlets[index];
    c.is_charging = o.charging;
    c.is_disabled = o.disabled;
    c.current_power_kw = o.kw;
    c.requested_power_kw = o.requested_kw;
    c.flow.output_kw = o.kw;
    c.profile_kw = o.limit;
    c.total_revenue = o.revenue;
    c.current_fault = o.active_fault;
    c.fault_discovered = o.fault_reported;
    c.fault_is_detected = o.fault_reported;
    c.connectors.engaged = o.engaged;
    c.connectors.jammed = o.jammed;
    c.connectors.finish = o.finish;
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
        if let Some(property) = &s.property
            && !property.transformers.is_empty()
        {
            for bank in &property.transformers {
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
        let state = match v.stage.as_str() {
            "drive" => DriverState::Arriving,
            "queue" => DriverState::Queued,
            "depart" => DriverState::Leaving,
            _ if v.outlet.is_some_and(|i| s.outlets[i].charging) => DriverState::Charging,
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
                inlet: v.inlet,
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
) {
    if !session.dirty {
        return;
    }
    session.dirty = false;
    let Some(s) = session.sample() else {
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
        if let Some(property) = &s.property {
            for mut t in &mut transformers {
                if let Some(current) = property
                    .transformers
                    .iter()
                    .find(|b| b.grid_pos == t.grid_pos && b.site_id == t.site_id)
                {
                    t.clone_from(current);
                }
            }
        }
        installed
    } else {
        let Some((_, plan)) = session.plans.iter().find(|(layout, _)| *layout == s.layout) else {
            return;
        };
        projection.generation = session.generation();
        let installed = projection.enter(&mut commands, &mut sites, plan, &s);
        if let Some(frame) = session.displayed_frame() {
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
        }
        selected.0 = None;
        installed
    };
    if let Some(frame) = session.displayed_frame()
        && let Some(company) = &frame.company
    {
        game.clone_from(&company.game);
        if let Some(awards) = achievements.as_mut() {
            awards.clone_from(&company.achievements);
        }
        let calendar = super::company::calendar(company.day);
        (clock.day, clock.month, clock.year) = (calendar.day, calendar.month, calendar.year);
    } else if let Some(frame) = session.displayed_frame() {
        clock.day = s.period.saturating_add(1);
        game.cash = frame.cash_cents as f32 / 100.;
        game.sessions_completed = frame
            .sites
            .iter()
            .map(|s| s.sessions)
            .sum::<u64>()
            .min(i32::MAX as u64) as i32;
        game.total_energy_delivered_kwh =
            frame.sites.iter().map(|s| s.energy.vehicle).sum::<f64>() as f32;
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
    clock.total_real_time = s.tick as f32 / kwt_server::HZ as f32;
    clock.total_game_time = clock.total_real_time;
    if let Some(current) = sites.owned_sites.get_mut(&site.site_id) {
        if let Some(p) = &s.property {
            current.site_upgrades.clone_from(&p.upgrades);
            current.service_strategy.clone_from(&p.strategy);
            current.demand_state.traffic = p.traffic;
            current.solar_state.clone_from(&p.solar);
            current.bess_state.clone_from(&p.battery);
            current.utility_meter.clone_from(&p.meter);
            current.total_revenue = p.revenue;
            current.sessions_today = p.sessions_today;
            current.parts_cart = p.cart;
            [
                current.pending_maintenance,
                current.pending_amenity,
                current.pending_warranty,
            ] = p.costs;
            if let Some(profile) = profile.as_mut() {
                profile.character = Some(p.hero.kind);
                profile.name = p.hero.kind.display_name().to_owned();
            }
            if let Some(assignment) = hero.as_mut() {
                assignment.clone_from(&p.hero.assignment);
                if assignment.activity != HeroActivity::Idle
                    && let Some(i) = s.outlets.iter().position(|o| Some(o.pad) == p.hero.pad)
                {
                    assignment.reattach(current.id, projection.chargers[i]);
                }
            }
        }
        current.driver_count = s.visits.len();
        current.service_strategy.pricing.flat.price_kwh = s.price;
        current.grid_import = s.grid;
        current.phase_loads = s.phases.clone();
        current.voltage_state = s.voltage.clone();
        current.total_sessions = s.sessions.min(i32::MAX as u64) as i32;
        current.energy_delivered_kwh_today = s.energy.vehicle as f32;
        current.utility_meter.energy = s.energy;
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
