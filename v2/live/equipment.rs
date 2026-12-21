//! The cabinet lives on the linked pad. Never infer charging from proximity:
//! the actual driver session determines which lead should be connected.
use super::{
    Scene, Status, charger,
    connector_status::{Condition, Severity},
    handling,
};
use charger::instruments::{Instrument, Readout, Stock};
pub(super) mod lead;
mod selection;
use bevy::{light::NotShadowCaster, prelude::*};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, ChargerType, ConnectorOperation, Driver, DriverState, PlugPhase,
    },
    resources::{
        HeroActivity, HeroAssignment, MultiSiteManager, PlayerProfile, SelectedChargerEntity,
        SiteState, SiteSupply, TechStatus, TechnicianApproach, TechnicianState,
    },
    systems::AdScreenPanel,
};
pub(super) use selection::{BayPicker, Footprint as BayFootprint};
use std::collections::HashMap;

pub(super) fn catalog(
    tool: kilowatt_tycoon::resources::BuildTool,
) -> Option<(usize, &'static str)> {
    use kilowatt_tycoon::resources::BuildTool::*;
    Some(match tool {
        ChargerL2 => (1, "AC for longer stays"),
        ChargerDCFC50 => (2, "Entry-level fast charging"),
        ChargerDCFC100 => (5, "Includes an ad display"),
        ChargerDCFC150 => (3, "Fast charging for busy sites"),
        ChargerDCFC350 => (4, "High-power fleet charging"),
        ChargerMCS1000 => (charger::MCS, "Quarry machines and semis"),
        _ => return None,
    })
}

pub(super) fn model_for(charger: &Charger) -> usize {
    // The same power rating can occur on either connector family. Use
    // the station's electrical type and physical lead count before sizing
    // the enclosure, including when loading the original 22 kW AC units.
    match charger.charger_type {
        ChargerType::AcLevel2 => 1,
        ChargerType::DcFast
            if charger.lead_set().a == kilowatt_tycoon::components::ConnectorStandard::Mcs =>
        {
            charger::MCS
        }
        ChargerType::DcFast if charger.lead_count() == 1 => 5,
        ChargerType::DcFast if charger.rated_power_kw <= 50. => 2,
        ChargerType::DcFast if charger.rated_power_kw <= 150. => 3,
        ChargerType::DcFast => 4,
    }
}

#[derive(PartialEq, Clone, Copy)]
struct Cabinet {
    model: usize,
    leads: kilowatt_tycoon::components::LeadSet,
    rating: f32,
    finish: u8,
    upgraded: [bool; 2],
    number: usize,
    position: Vec3,
    rotation: Quat,
}
#[derive(Default)]
pub(super) struct Cabinets {
    units: HashMap<Entity, (Entity, Cabinet, Instrument)>,
    stock: Stock,
    highlight: selection::Highlight,
    visits: HashMap<Entity, Visit>,
}

#[derive(Clone, Copy)]
struct Visit {
    phase: Option<PlugPhase>,
    state: DriverState,
    delivered: f32,
    request: f32,
}

/// Both the LCD and the marker read the live job. Arriving, waiting for
/// access or holding a probe on an idle unit never starts a progress bar.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Repairs<'w> {
    hero: Res<'w, HeroAssignment>,
    tech: Res<'w, TechnicianState>,
    requests: Res<'w, kilowatt_tycoon::resources::RepairRequestRegistry>,
    approach: Res<'w, TechnicianApproach>,
    profile: Res<'w, PlayerProfile>,
}

/// A job is only complete once the simulation clears the fault.
pub(super) fn repair_percent(progress: f32) -> u8 {
    (progress * 100.).round().clamp(0., 99.) as u8
}

impl Repairs<'_> {
    pub(super) fn booking(&self, c: &Charger) -> Option<(f32, bool)> {
        let request = self.requests.get(c.connectors.callout?)?;
        let after_visit =
            request.status == kilowatt_tycoon::resources::RepairRequestStatus::WaitingForBay;
        Some((request.service?.total(), after_visit))
    }

    pub(super) fn progress(&self, id: Entity, c: &Charger, site: &SiteState) -> Option<f32> {
        if c.connectors.jammed {
            return None;
        }
        if self.tech.active_charger() == Some(id)
            && self.tech.destination_site_id() == Some(site.id)
            && self.tech.status() == TechStatus::Repairing
            && self.approach.0 != Some(id)
        {
            let total = if let Some(request) = c.connectors.callout {
                self.requests.get(request)?.service?.work_seconds
            } else {
                let fault = c.current_fault.filter(|f| f.requires_technician())?;
                kilowatt_tycoon::systems::repair_duration(fault, Some(site), &self.profile)
            };
            let remaining = self.tech.repair_remaining()?;
            return (remaining < total).then(|| (1. - remaining / total).clamp(0., 1.));
        }
        // The hero's repair or on-site restart of this cabinet.
        (c.current_fault.is_some()
            && self.hero.guards(site.id, id)
            && self.hero.activity == HeroActivity::Repairing)
            .then(|| self.hero.progress())
    }
}

/// A physical connection owns the screen even if a new arrival has
/// already reserved the dispenser or the driver has been rerouted.
fn index_visit(table: &mut HashMap<Entity, Visit>, d: &Driver, op: Option<&ConnectorOperation>) {
    let mut insert = |id, phase| {
        let visit = Visit {
            phase,
            state: d.state,
            delivered: d.charge_received_kwh,
            request: d.charge_needed_kwh,
        };
        let priority = |v: &Visit| {
            (
                v.phase.is_some(),
                v.state == DriverState::Charging,
                v.state == DriverState::Arriving,
            )
        };
        table
            .entry(id)
            .and_modify(|old| {
                if priority(&visit) > priority(old) {
                    *old = visit;
                }
            })
            .or_insert(visit);
    };
    if let Some(op) = op {
        insert(op.charger, Some(op.phase));
    }
    if let Some(id) = d.assigned_charger
        && op.is_none_or(|op| op.charger != id)
    {
        insert(id, None);
    }
}

fn readout(supply: SiteSupply, c: &Charger, visit: Option<&Visit>) -> Readout {
    let phase = visit.and_then(|v| v.phase);
    let status = if c.current_fault.is_some() || c.rack_offline() {
        Status::Fault
    } else if c.is_disabled {
        Status::Disabled
    } else if matches!(phase, Some(PlugPhase::Stuck | PlugPhase::Returning)) {
        // The lock has opened, but the driver is still walking back to
        // the handle. Keep the return prompt up until it is stowed.
        Status::Returning
    } else if c.is_charging && c.current_power_kw > 0. {
        Status::Charging
    } else if c.is_charging || phase == Some(PlugPhase::Seated) {
        Status::Held
    } else if phase == Some(PlugPhase::Fitting) {
        Status::Connecting
    } else if visit.is_some_and(|v| v.state == DriverState::Arriving) {
        Status::Reserved
    } else {
        match Condition::worst(c, false).map(|(_, state)| state.severity) {
            Some(Severity::Worn) => Status::Worn,
            Some(Severity::Urgent) => Status::ReplaceSoon,
            _ => Status::Available,
        }
    };
    let (power, energy, total) = if status == Status::Charging {
        let (delivered, target) = visit.map_or((0., 0.), |v| (v.delivered, v.request));
        (c.current_power_kw, delivered, target)
    } else {
        (0., 0., 0.)
    };
    Readout {
        powered: supply.feeds(c),
        status,
        deci_kw: (power * 10.).round() as u16,
        deci_kwh: (energy * 10.).round() as u16,
        progress: if total > 0. {
            (energy / total * 100.).clamp(0., 100.).round() as u8
        } else {
            0
        },
    }
}

/// Place the lens inside the clear area between the slab and the tyre
/// stop. The compact AC head has a lower, narrower console.
pub(super) fn meter_view(
    base: Transform,
    model: usize,
    side: f32,
    t: f32,
    fit: f32,
) -> super::Orbit {
    let ac = model == 1;
    let view = base.rotation * vec3(side * (0.43 - t * 0.16), 0., 1.);
    super::Orbit {
        focus: base.transform_point(vec3(
            0.,
            if ac { 1.089 } else { 1.30 },
            charger::size(model).depth * 0.5 + 0.034,
        )),
        distance: (1.32 - t * 0.28) * if ac { 0.79 } else { 1. },
        pitch: 0.056,
        yaw: view.x.atan2(view.z),
        fit,
    }
}

/// The cabinet, retractor and cable holsters share this foundation and yaw.
pub(super) fn mounting(scene: &Scene, site: &SiteState, pad: (i32, i32)) -> Transform {
    kilowatt_tycoon::helpers::footpaths::mounting(
        &super::input::SiteProjection {
            center: scene.center - site.world_offset(),
        },
        &site.grid,
        pad,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync(
    mut commands: Commands,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    server: Res<AssetServer>,
    chargers: Query<(Entity, Ref<Charger>, &BelongsToSite)>,
    customers: Query<(&Driver, Option<&ConnectorOperation>)>,
    repairs: Repairs,
    frames: Query<(&AdScreenPanel, &Sprite)>,
    selected: Res<SelectedChargerEntity>,
    mode: Res<super::ViewMode>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: Local<Cabinets>,
    garage: Res<super::garage::Garage>,
) {
    let Cabinets {
        units,
        stock,
        highlight,
        visits,
    } = &mut *cache;
    let target = selected
        .0
        .filter(|_| scene.active && mode.photo.is_none())
        .and_then(|id| chargers.get(id).ok())
        .and_then(|(_, charger, owner)| {
            let site = sites.active_site().filter(|s| s.id == owner.site_id)?;
            Some((site, charger.grid_position?))
        });
    highlight.update(target, &scene, &mut commands, &mut meshes, &mut materials);
    let manual = garage.active.as_ref().map(|s| s.unit());
    units.retain(|key, (entity, _, _)| {
        if Some(*key) != manual
            && chargers
                .get(*key)
                .is_ok_and(|(_, _, owner)| Some(owner.site_id) == scene.site)
        {
            true
        } else {
            commands.entity(*entity).try_despawn();
            false
        }
    });
    let Some(site) = sites.active_site() else {
        return;
    };
    visits.clear();
    for (driver, op) in &customers {
        index_visit(visits, driver, op);
    }
    for (entity, charger, owner) in &chargers {
        // Let WebGL present the updated balance and pad before the first
        // cabinet requests new shader variants. Simulation stays immediate.
        if cfg!(target_arch = "wasm32") && charger.is_added() {
            continue;
        }
        let c = &*charger;
        if Some(entity) == manual || owner.site_id != site.id {
            continue;
        }
        let Some((x, y)) = c.grid_position else {
            continue;
        };
        let model = model_for(c);
        let mut state = readout(site.supply, c, visits.get(&entity));
        if state.powered
            && let Some(progress) = repairs.progress(entity, c, site)
        {
            state.status = Status::Servicing;
            state.progress = repair_percent(progress);
        }
        let Transform {
            translation: position,
            rotation,
            ..
        } = mounting(&scene, site, (x, y));
        let number =
            c.id.strip_prefix("chg_")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .max(1);
        let cabinet = Cabinet {
            model,
            leads: c.lead_set(),
            rating: c.rated_power_kw,
            finish: c.connectors.finish,
            upgraded: c.connectors.reinforced_guide,
            position,
            rotation,
            number,
        };
        if let Some((old, prior, instrument)) = units.get_mut(&entity) {
            if *prior == cabinet {
                // The simulation owns playback. Keep the status page on the
                // kiosk until a real video frame is available.
                let frame = if model == 5 && c.video_ad_enabled {
                    frames
                        .iter()
                        .find(|(panel, _)| panel.charger_entity == entity && panel.playing())
                        .map(|(_, sprite)| &sprite.image)
                } else {
                    None
                };
                stock.update(
                    instrument,
                    state,
                    frame,
                    &mut meshes,
                    &mut materials,
                    &mut commands,
                );
                continue;
            }
            commands.entity(*old).try_despawn();
        }
        let mut meter = None;
        let root = commands
            .spawn((
                Transform::from_translation(position).with_rotation(rotation),
                Visibility::default(),
            ))
            .with_children(|parent| {
                meter = Some(stock.mount(
                    parent,
                    &mut meshes,
                    &mut materials,
                    model,
                    cabinet.leads,
                    number,
                    c.rated_power_kw,
                    cabinet.finish,
                    cabinet.upgraded,
                    site.archetype != kilowatt_tycoon::resources::SiteArchetype::Marina
                        && !site.grid.charger_bay_for_pad(x, y).is_some_and(|(i, j)| {
                            site.grid.get_content(i, j)
                                == kilowatt_tycoon::resources::TileContent::SledBay
                        }),
                    state,
                    server.load("kw://v2/art/charger/atlas.png"),
                ));
                let contact = if model == 1 {
                    vec2(0.86, 0.72)
                } else {
                    vec2(1.72, 1.34)
                };
                parent.spawn((
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(contact.x, contact.y))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color_texture: Some(server.load("kw://v2/art/contact.png")),
                        alpha_mode: AlphaMode::Blend,
                        unlit: true,
                        ..default()
                    })),
                    Transform::from_xyz(0., 0.004, 0.),
                    NotShadowCaster,
                ));
            })
            .id();
        units.insert(entity, (root, cabinet, meter.expect("mounted instrument")));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn leads(
    mut commands: Commands,
    take: Option<Res<super::dirtworks::film::Take>>,
    chargers: Query<(
        Entity,
        &Charger,
        &BelongsToSite,
        Has<kilowatt_tycoon::components::SeveredCable>,
    )>,
    sites: Res<MultiSiteManager>,
    scene: Res<Scene>,
    work: Res<handling::Handling>,
    people: Res<super::people::Actors>,
    mut cache: ResMut<lead::Leads>,
    garage: Res<super::garage::Garage>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    use kilowatt_tycoon::components::FaultType;
    let stations = chargers.iter().filter_map(|(entity, c, owner, cut)| {
        let site = sites.active_site()?;
        if site.id != owner.site_id || !scene.active {
            return None;
        }
        let base = mounting(&scene, site, c.grid_position?);
        let active = work.deployment(entity).map(|(id, motion)| {
            // The waiting driver has stepped away. Solve the moving
            // cable against the person actually supporting its weight.
            let rescue = motion.rescue.filter(|r| !r.withdrawing());
            let (feet, pull, legs) = match rescue {
                Some(r) => {
                    let legs = match r.helper {
                        super::handling::Helper::Operator => None,
                        super::handling::Helper::Technician(worker) => people.legs.get(&worker),
                    };
                    (r.stance.translation, r.effort(), legs)
                }
                None => (
                    motion.root.translation,
                    motion.action.effort,
                    people.legs.get(&id),
                ),
            };
            lead::Deployment {
                legs: legs.copied(),
                engaged: motion.stationed(),
                indicator: motion.indicator(),
                pull: pull.max(0.),
                latch: motion.latch,
                side: motion.side,
                plug: motion.plug,
                vehicle: Some((motion.body, motion.bounds)),
                actor: motion.board.is_none().then_some(feet),
            }
        });
        let active = active.or_else(|| take.as_ref()?.lead(entity));
        use kilowatt_tycoon::systems::garage::Assembly;
        let job = garage.active.as_ref().filter(|s| s.unit() == entity);
        let heads = job.map_or([Assembly::Original; 2], |s| s.displayed_heads());
        let wear = std::array::from_fn(|i| {
            if heads[i] == Assembly::Replacement {
                default()
            } else {
                c.connectors.heads[i].finishes()
            }
        });
        let leads = c.lead_set();
        Some(lead::Station {
            leads,
            condition: std::array::from_fn(|i| {
                if i < leads.count() && heads[i] == Assembly::Original {
                    Condition::installed(c, i, cut).severity
                } else {
                    Severity::Normal
                }
            }),
            suspension: lead::Suspension::at(site),
            out: heads.map(|a| a == Assembly::Empty),
            service: job.is_some(),
            loot: people.loot.get(&entity).map(|t| t.lead),
            grind: people.cuts.get(&entity).copied(),
            damage: std::array::from_fn(|i| match c.current_fault {
                _ if i != c.service_head() || heads[i] != Assembly::Original => None,
                Some(FaultType::CableDamage) if cut => Some(lead::Damage::Cut),
                Some(FaultType::CableTheft) => Some(lead::Damage::Stolen),
                _ => None,
            }),
            wear,
            entity,
            model: model_for(c),
            base,
            active,
        })
    });
    cache.sync(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        work.delta,
        stations,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChargerType::{AcLevel2, DcFast};

    #[test]
    fn the_connected_driver_owns_the_meter_in_either_query_order() {
        let id = Entity::from_raw_u32(1).unwrap();
        let next = Entity::from_raw_u32(2).unwrap();
        let inbound = Driver {
            state: DriverState::Arriving,
            assigned_charger: Some(id),
            ..default()
        };
        let connected = Driver {
            state: DriverState::Charging,
            assigned_charger: Some(next),
            charge_received_kwh: 8.33,
            charge_needed_kwh: 35.,
            ..default()
        };
        let op = ConnectorOperation {
            charger: id,
            phase: PlugPhase::Seated,
        };
        let c = Charger {
            is_charging: true,
            current_power_kw: 138.04,
            ..default()
        };
        for reverse in [true, false] {
            let mut entries = [(&inbound, None), (&connected, Some(&op))];
            if reverse {
                entries.reverse()
            }
            let mut table = HashMap::new();
            for (d, op) in entries {
                index_visit(&mut table, d, op);
            }
            assert_eq!(
                readout(SiteSupply::AcAndDc, &c, table.get(&id)),
                Readout {
                    powered: true,
                    status: Status::Charging,
                    deci_kw: 1380,
                    deci_kwh: 83,
                    progress: 24,
                }
            );
            assert_eq!(table[&next].phase, None);
        }
    }

    #[test]
    fn a_disabled_or_failed_charger_still_has_a_powered_console() {
        let mut charger = Charger {
            charger_type: ChargerType::DcFast,
            rated_power_kw: 100.,
            is_disabled: true,
            ..default()
        };
        let disabled = readout(SiteSupply::AcAndDc, &charger, None);
        assert_eq!(disabled.status, Status::Disabled);
        assert!(disabled.powered);
        charger.is_disabled = false;
        for module in &mut charger.rack.modules {
            module.tripped = true;
        }
        let failed = readout(SiteSupply::AcAndDc, &charger, None);
        assert_eq!(failed.status, Status::Fault);
        assert!(failed.powered);
        charger.isolated = true;
        assert!(!readout(SiteSupply::AcAndDc, &charger, None).powered);
        charger.isolated = false;
        assert_eq!(readout(SiteSupply::AcAndDc, &charger, None), failed);
    }

    #[test]
    fn wear_changes_idle_lights_without_hiding_an_active_session() {
        use kilowatt_tycoon::components::LeadWear;
        let mut c = Charger::default();
        let state = |c: &Charger| readout(SiteSupply::AcAndDc, c, None).status;
        c.connectors.heads[1].latch = LeadWear::WORN;
        assert_eq!(state(&c), Status::Worn);
        c.connectors.heads[1].latch = LeadWear::URGENT;
        assert_eq!(state(&c), Status::ReplaceSoon);
        c.is_charging = true;
        c.current_power_kw = 33.;
        assert_eq!(state(&c), Status::Charging);
        c.is_charging = false;
        c.fit_new_lead(1);
        assert_eq!(state(&c), Status::Available);
    }

    #[test]
    fn held_damaged_and_returned_leads_show_no_stale_power() {
        let mut c = Charger::default();
        let mut visit = Visit {
            state: DriverState::Arriving,
            phase: None,
            request: 40.,
            delivered: 43.,
        };
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, None).status,
            Status::Available
        );
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Reserved
        );
        visit.phase = Some(PlugPhase::Fitting);
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Connecting
        );
        visit.phase = Some(PlugPhase::Seated);
        c.is_charging = true;
        c.current_power_kw = 0.;
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Held
        );
        c.current_power_kw = 143.;
        assert_eq!(readout(SiteSupply::AcAndDc, &c, Some(&visit)).progress, 100);
        c.is_charging = false;
        visit.phase = Some(PlugPhase::Stuck);
        c.current_fault = Some(kilowatt_tycoon::components::FaultType::StuckConnector);
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Fault
        );
        c.current_fault = None;
        let released = readout(SiteSupply::AcAndDc, &c, Some(&visit));
        assert_eq!(released.status, Status::Returning);
        assert_eq!(released.deci_kw, 0);
        visit.phase = Some(PlugPhase::Returning);
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Returning
        );
        c.is_disabled = true;
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)).status,
            Status::Disabled
        );
        c.current_fault = Some(kilowatt_tycoon::components::FaultType::CableDamage);
        assert_eq!(
            readout(SiteSupply::AcAndDc, &c, Some(&visit)),
            Readout {
                powered: true,
                status: Status::Fault,
                deci_kw: 0,
                deci_kwh: 0,
                progress: 0,
            }
        );
    }

    #[test]
    fn hardware_matches_the_simulated_contacts_even_for_equal_ratings() {
        for (charger_type, rated_power_kw, expected) in [
            (AcLevel2, 7., 1),
            (AcLevel2, 11.5, 1),
            (AcLevel2, 22., 1),
            (DcFast, 20., 5),
            (DcFast, 22., 2),
            (DcFast, 50., 2),
            (DcFast, 100., 5),
            (DcFast, 150., 3),
            (DcFast, 350., 4),
            (DcFast, 1000., charger::MCS),
        ] {
            let mut unit = Charger {
                charger_type,
                rated_power_kw,
                leads: (expected == charger::MCS)
                    .then(|| kilowatt_tycoon::resources::ChargerPadType::MCS1000.lead_set()),
                ..default()
            };
            let model = model_for(&unit);
            assert_eq!(model, expected);
            assert_eq!(charger::dual(model), unit.lead_count() == 2);
            for head in 0..unit.lead_count() {
                unit.mate_connector(head, 10.);
                let lead = unit.connectors.heads[head];
                kilowatt_tycoon::systems::release_connector(&mut unit, 10.);
                for (i, wear) in lead.contacts.into_iter().enumerate() {
                    assert_eq!(wear > 0., charger::used_pins(model).contains(&i));
                }
            }
        }
    }
}
