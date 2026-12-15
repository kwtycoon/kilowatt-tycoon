//! Send the selected operator on foot. The game only receives an assignment
//! after the visible model has reached the chosen charger. A redirect removes
//! the old guard immediately and never authorizes a repair at a new price.
use super::{motion::Action, walk::Floor, *};
use crate::live::{equipment, traffic};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, FaultType, Hacker, HackerPhase, HackerTarget, Robber,
        RobberPhase,
    },
    resources::{GameClock, HeroActivity, HeroAssignment, TechnicianState},
};

#[derive(Component, Copy, Clone, Eq, PartialEq)]
pub(in crate::live) enum Order {
    Move,
    Unit,
    Help(Entity, Entity),
    Intercept,
    Cancel,
    Recall,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    Point(Vec2),
    Unit(Entity, Option<RepairQuote>),
}

/// A new failure of the same kind during the walk still needs a new quote.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct RepairQuote {
    fault: FaultType,
    occurred_at: Option<f32>,
    price: f32,
}

impl Target {
    fn unit(self) -> Option<Entity> {
        match self {
            Target::Point(_) => None,
            Target::Unit(id, _) => Some(id),
        }
    }
}

struct Trip {
    target: Target,
    goal: Vec2,
    facing: Option<Quat>,
    route: Vec<Vec2>,
    refresh: f32,
    revision: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Panel {
    pub unit: Entity,
    pub reader: Transform,
    pub reach: f32,
}

#[derive(Resource, Default)]
pub(in crate::live) struct Patrol {
    site: Option<SiteId>,
    pub(in crate::live) choosing: bool,
    next: Option<Target>,
    trip: Option<Trip>,
    sidestep: Vec<Vec2>,
    recheck: f32,
    freeing_plug: bool,
    pub(super) service_gear: bool,
    in_garage: bool,
    pub(super) panel: Option<Panel>,
    restored: Option<(Entity, f32)>,
    notice: Option<(&'static str, f32)>,
    pub(super) away: bool,
}

impl Patrol {
    pub(in crate::live) fn walking_to(&self, entity: Entity) -> bool {
        self.trip
            .as_ref()
            .is_some_and(|t| t.target.unit() == Some(entity))
    }

    pub(super) fn destination(&self) -> Option<Vec2> {
        self.trip.as_ref().map(|t| t.goal)
    }

    pub(super) fn directions(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.trip.iter().flat_map(|t| t.route.iter().rev().copied())
    }

    pub(super) fn message(&self) -> Option<&'static str> {
        self.notice.map(|n| n.0)
    }

    pub(in crate::live) fn notify(&mut self, text: &'static str) {
        self.notice = Some((text, 2.5));
    }

    pub(super) fn status(&self, hero: &HeroAssignment) -> Option<String> {
        if self.freeing_plug && !hero.releasing_connector() {
            return Some("Going to the plug".into());
        }
        if let Some(trip) = &self.trip {
            return Some(match trip.target {
                Target::Point(_) => "Moving".into(),
                Target::Unit(_, Some(_)) => "On the way to repair".into(),
                Target::Unit(_, None) => "On the way to guard".into(),
            });
        }
        Some(match hero.activity {
            HeroActivity::Idle if self.away => "Standing by".into(),
            HeroActivity::Idle => return None,
            HeroActivity::Guarding
                if self
                    .restored
                    .is_some_and(|(id, _)| hero.target().is_some_and(|(_, unit)| unit == id)) =>
            {
                "Repair complete   ·   On guard".into()
            }
            HeroActivity::Guarding => "On guard   ·   Frees stuck plugs".into(),
            HeroActivity::Preparing if self.panel.is_some_and(|p| p.reach >= 1.) => {
                "Tester connected".into()
            }
            HeroActivity::Preparing if self.panel.is_some() => "Connecting tester".into(),
            HeroActivity::Preparing => "Going to the panel".into(),
            HeroActivity::Repairing if hero.releasing_connector() => {
                format!("Freeing connector   {:.0}%", 100. * hero.progress())
            }
            HeroActivity::Repairing => format!(
                "Repairing   {}%",
                equipment::repair_percent(hero.progress())
            ),
            HeroActivity::Assisting => format!(
                "Repairing with tech   ·   2×   ·   {}%",
                equipment::repair_percent(hero.progress())
            ),
            HeroActivity::Waiting => "Waiting for access".into(),
            HeroActivity::NeedsFunds => "Insufficient funds".into(),
        })
    }

    pub(in crate::live) fn command(
        &self,
        entity: Entity,
        c: &Charger,
        site: &SiteState,
        tech: &TechnicianState,
        hero: &HeroAssignment,
        kind: CharacterKind,
    ) -> String {
        let name = call_sign(kind);
        if self.walking_to(entity) {
            return format!("Recall {name}   ·   On the way");
        }
        let present = hero.guards(site.id, entity);
        if present && hero.activity == HeroActivity::Assisting {
            return format!("Recall {name}   ·   Tech continues alone");
        }
        if present && hero.activity == HeroActivity::Repairing && !c.connectors.jammed {
            return format!("Recall {name}   ·   Stop repair");
        }
        if c.connectors.jammed && !present && !tech.is_charger_queued(entity) {
            return format!("Send {name} to free cable   [H]");
        }
        if present
            && !matches!(
                hero.activity,
                HeroActivity::Guarding | HeroActivity::NeedsFunds
            )
        {
            return format!("{}   ·   Recall", self.status(hero).unwrap_or_default());
        }
        if tech.is_charger_queued(entity) {
            if !present && !c.connectors.jammed {
                return format!("Send {name}   ·   2× repair speed   [H]");
            }
        } else if c.current_fault.is_some() && kilowatt_tycoon::systems::garage::eligible(c) {
            return format!("Garage with {name}   [H]");
        } else if let Some(quote) = HeroAssignment::quote(site, c) {
            return format!("Repair with {name}   ·   ${quote:.0}   [H]");
        }
        if present {
            format!("Recall {name}   ·   On guard")
        } else {
            format!("Send {name} to guard   [H]")
        }
    }
}

pub(in crate::live) fn call_sign(kind: CharacterKind) -> &'static str {
    match kind {
        CharacterKind::Ant => "Ant",
        CharacterKind::Mallard => "Mallard",
        CharacterKind::Raccoon => "Doc",
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Patrol>()
        .init_resource::<MapCache>()
        .add_systems(
            Update,
            order
                .after(crate::live::photo::toggle)
                .before(super::input)
                .before(GameSystemSet::BuildInput)
                .before(states::toggle_pause)
                .before(management::escape)
                .run_if(in_state(AppState::Playing))
                .run_if(world_input_enabled),
        )
        .add_systems(
            PostUpdate,
            advance
                .after(super::place)
                .before(TransformSystems::Propagate)
                .before(UiSystems::Prepare),
        );
}

#[allow(clippy::too_many_arguments)]
fn order(
    (scene, sites, profile): (Res<Scene>, Res<MultiSiteManager>, Res<PlayerProfile>),
    mut mode: ResMut<ViewMode>,
    mut visit: ResMut<VisitCamera>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    projection: WorldProjection,
    picker: equipment::BayPicker,
    buttons: Query<(Ref<Interaction>, Option<&Order>)>,
    (build, tech, energy): (Res<BuildState>, Res<TechnicianState>, Res<EnergyView>),
    mut selected: ResMut<SelectedChargerEntity>,
    units: Query<(Entity, &Charger, &BelongsToSite)>,
    mut patrol: ResMut<Patrol>,
    hero: Res<HeroAssignment>,
    threats: Query<(Option<&Robber>, Option<&Hacker>, Option<&HackerTarget>)>,
    drivers: Query<&kilowatt_tycoon::components::ConnectorOperation>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    if !scene.active
        || profile.character.is_none()
        || mode.flat
        || mode.locations
        || mode.photo.is_some()
        || energy.open
    {
        patrol.choosing = false;
        return;
    }
    let button = buttons.iter().find_map(|(press, action)| {
        (press.is_changed() && *press == Interaction::Pressed)
            .then_some(action)
            .flatten()
            .copied()
    });
    let key = keys.just_pressed(KeyCode::KeyH)
        && !keys.any_pressed([
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ]);
    // Escape puts the placement tool down before it closes Build. At that
    // point the inspector and its hero button can be open beside the drawer.
    // A deliberate order returns to the lot. Never turn a placement gesture
    // or a click in the drawer into an order on the ground behind it.
    if mode.drawer {
        patrol.choosing = false;
        if build.selected_tool != BuildTool::Select || !(key || button == Some(Order::Unit)) {
            return;
        }
        mode.drawer = false;
    }
    // Bind the order to the actual driver/cabinet pair shown on screen.
    // A late press after release must never become a purchase or a recall.
    let help = button.or_else(|| {
        (key && (selected.0.is_none() || mode.follow.enabled))
            .then(|| {
                buttons.iter().find_map(|(_, order)| {
                    order
                        .copied()
                        .filter(|cmd| matches!(cmd, Order::Help(_, _)))
                })
            })
            .flatten()
    });
    if let Some(Order::Help(driver, id)) = help {
        if let Ok((_, c, owner)) = units.get(id)
            && owner.site_id == site.id
            && c.connectors.jammed
            && drivers.get(driver).is_ok_and(|op| {
                op.charger == id && op.phase == kilowatt_tycoon::components::PlugPhase::Stuck
            })
            && !hero.guards(site.id, id)
            && !patrol.walking_to(id)
        {
            patrol.next = Some(Target::Unit(id, None));
            patrol.choosing = false;
        }
        return;
    }
    if build.selected_tool != BuildTool::Select {
        patrol.choosing = false;
        return;
    }
    if mode.follow.enabled {
        patrol.choosing = false;
        if (key || button == Some(Order::Intercept))
            && let Some(id) = mode.follow.target
            && let Ok((robber, hacker, target)) = threats.get(id)
        {
            let unit = robber
                .filter(|r| {
                    matches!(
                        r.phase,
                        RobberPhase::Stealing | RobberPhase::WalkingToCharger
                    )
                })
                .map(|r| r.target_charger)
                .or_else(|| {
                    hacker
                        .filter(|h| {
                            matches!(h.phase, HackerPhase::Hacking | HackerPhase::Infiltrating)
                        })
                        .and(target)
                        .map(|t| t.0)
                });
            if let Some(id) = unit
                && !hero.guards(site.id, id)
                && !patrol.walking_to(id)
            {
                patrol.next = Some(Target::Unit(id, None));
            }
        }
        return;
    }
    let cmd = button.or_else(|| {
        key.then_some(if selected.0.is_some() {
            Order::Unit
        } else {
            Order::Move
        })
    });
    let cancel = patrol.choosing && keys.just_pressed(KeyCode::Escape);
    if cancel || cmd == Some(Order::Cancel) {
        if cancel {
            keys.clear_just_pressed(KeyCode::Escape);
        }
        patrol.choosing = false;
        patrol.notice = None;
        return;
    }
    if cmd == Some(Order::Move) {
        patrol.choosing = !patrol.choosing;
        patrol.notice = None;
        mode.view_controls = false;
        mode.manage = false;
        if visit.meeting() {
            visit.toggle = true;
        }
        selected.0 = None;
        return;
    }
    if cmd == Some(Order::Recall) {
        patrol.next = Some(Target::Point(super::entrance(&scene, site).xz()));
        patrol.choosing = false;
        return;
    }
    if cmd == Some(Order::Unit) {
        let Some(id) = selected.0 else { return };
        let Ok((_, c, owner)) = units.get(id) else {
            return;
        };
        if owner.site_id != site.id {
            return;
        }
        let repair = c
            .current_fault
            .zip(HeroAssignment::quote(site, c))
            .map(|(fault, price)| RepairQuote {
                fault,
                occurred_at: c.fault_occurred_at,
                price,
            })
            .filter(|_| !tech.is_charger_queued(id));
        if patrol.walking_to(id)
            || (hero.guards(site.id, id)
                && (repair.is_none()
                    || !matches!(
                        hero.activity,
                        HeroActivity::Guarding | HeroActivity::NeedsFunds
                    )))
        {
            patrol.next = Some(Target::Point(super::entrance(&scene, site).xz()));
        } else {
            patrol.next = Some(Target::Unit(id, repair));
        }
        patrol.choosing = false;
        return;
    }
    if !patrol.choosing
        || !pointer.just_pressed
        || buttons.iter().any(|(v, _)| *v != Interaction::None)
    {
        return;
    }
    let Some(cursor) = pointer.screen_position else {
        return;
    };
    let Some(camera) = projection.active() else {
        return;
    };
    let Some(ray) = camera.ray(cursor) else {
        return;
    };
    let Some(world) = camera.world_at(cursor) else {
        return;
    };
    *pointer = GamePointer::default();
    let target = camera
        .charger_at(
            cursor,
            units.iter().filter_map(|(id, c, b)| {
                if b.site_id != site.id {
                    return None;
                }
                let (x, y) = c.grid_position?;
                Some((id, site.world_offset() + SiteGrid::grid_to_world(x, y)))
            }),
        )
        .or_else(|| picker.pick(ray));
    if let Some(id) = target {
        // A map tap is always free. For parts, first open the inspector
        // with the actual quote and wait for the explicit repair action.
        if let Ok((_, c, _)) = units.get(id)
            && !c.connectors.jammed
            && HeroAssignment::quote(site, c).is_some()
            && !tech.is_charger_queued(id)
        {
            selected.0 = Some(id);
            patrol.choosing = false;
            patrol.notify("Choose Repair to approve the parts cost");
            return;
        }
        patrol.next = Some(Target::Unit(id, None));
    } else {
        patrol.next = Some(Target::Point(scene.map(world).xz()));
    }
    patrol.choosing = false;
}

#[derive(Resource, Default)]
pub(super) struct MapCache(Option<(SiteId, u64, Floor)>);

impl MapCache {
    pub(super) fn cached(&self) -> Option<&Floor> {
        self.0.as_ref().map(|(_, _, floor)| floor)
    }

    pub(super) fn surface(&mut self, scene: &Scene, site: &SiteState) -> &Floor {
        if !self
            .0
            .as_ref()
            .is_some_and(|(id, revision, _)| *id == site.id && *revision == site.grid.revision)
        {
            self.0 = Some((site.id, site.grid.revision, Floor::new(scene, site)));
        }
        &self.0.as_ref().unwrap().2
    }
}

pub(super) fn stand(
    scene: &Scene,
    site: &SiteState,
    charger: &Charger,
    work: bool,
    lead: f32,
) -> Option<(Vec2, Quat)> {
    let base = equipment::mounting(scene, site, charger.grid_position?);
    let shape = crate::live::charger::size(equipment::model_for(charger));
    // The technician has a separate position at the panel during joint work.
    let offset = if work {
        vec3(-0.28, 0., shape.depth * 0.5 + 0.64)
    } else {
        guard_post(lead)
    };
    let face = if work {
        vec3(-shape.width * 0.21, 0., shape.depth * 0.5) - offset
    } else {
        // Keep the open bays in sight while on guard.
        vec3(0.95 * lead, 0., 0.65)
    };
    Some((
        base.transform_point(offset).xz(),
        base.rotation * Quat::from_rotation_y(face.x.atan2(face.z)),
    ))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn advance(
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    (clock, time, build): (Res<GameClock>, Res<Time>, Res<BuildState>),
    mode: Res<ViewMode>,
    state: Res<State<AppState>>,
    mut hosts: Query<(&Host, &mut Transform, &mut Action, &mut Visibility)>,
    garage: Res<crate::live::garage::Garage>,
    units: Query<(&Charger, &BelongsToSite)>,
    traffic: Res<traffic::Poses>,
    handling: Res<crate::live::handling::Handling>,
    tech: Res<TechnicianState>,
    drivers: Query<&Driver>,
    mut hero: ResMut<HeroAssignment>,
    mut patrol: ResMut<Patrol>,
    mut map: ResMut<MapCache>,
) {
    let Some(site) = sites
        .active_site()
        .filter(|s| scene.active && scene.site == Some(s.id))
    else {
        if patrol.site.is_some() {
            *patrol = default();
            map.0 = None;
            hero.clear();
        }
        return;
    };
    let goal = patrol
        .next
        .and_then(Target::unit)
        .or_else(|| patrol.trip.as_ref()?.target.unit())
        .or_else(|| hero.target().map(|(_, id)| id));
    let helping = goal.is_some_and(|id| units.get(id).is_ok_and(|(c, _)| c.connectors.jammed));
    let holding = handling.rescuer(crate::live::handling::Helper::Operator);
    patrol.freeing_plug = helping && goal.is_some_and(|id| !tech.is_charger_queued(id));
    // Keep the cup, meter and spare display connector packed until the
    // customer has taken their cable all the way back to the holster.
    patrol.service_gear = patrol.freeing_plug
        || holding.is_some()
        || (patrol.service_gear && goal.is_some_and(|id| handling.deployment(id).is_some()));
    let closing = clock.day_ending && !helping && holding.is_none();
    let leaving = closing || !matches!(state.get(), AppState::Playing | AppState::Paused);
    if patrol.site != Some(site.id) || leaving {
        *patrol = Patrol {
            site: Some(site.id),
            ..default()
        };
        map.0 = None;
        // The first frame of a restored site already has the new entity ID
        // for a stationed operator. The host mesh may arrive several frames later.
        if leaving || !hero.target().is_some_and(|(id, _)| id == site.id) {
            hero.clear();
        }
    }
    let Ok((host, mut pose, mut action, mut visible)) = hosts.single_mut() else {
        return;
    };
    if let Some(s) = garage.active.as_ref()
        && let Some(at) = s.walking_pose()
    {
        map.surface(&scene, site);
        *pose = at;
        *action = if s.travelling() {
            Action::Walk
        } else {
            Action::Idle
        };
        *visible = if s.show_worker() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        patrol.in_garage = true;
        patrol.service_gear = true;
        return;
    }
    if std::mem::take(&mut patrol.in_garage) {
        *visible = Visibility::Inherited;
    }
    if closing && host.site == site.id {
        pose.translation = super::entrance(&scene, site);
        pose.rotation = Quat::from_rotation_y(HOST_YAW);
        *action = Action::Idle;
        return;
    }
    if host.site != site.id || *state.get() != AppState::Playing {
        return;
    }
    let elapsed = time.delta_secs().min(0.15);
    if let Some((msg, remaining)) = patrol.notice {
        patrol.notice = (remaining > elapsed).then_some((msg, remaining - elapsed));
    }
    if let Some((unit, remaining)) = patrol.restored {
        patrol.restored = (remaining > elapsed
            && units
                .get(unit)
                .is_ok_and(|(c, _)| c.current_fault.is_none()))
        .then_some((unit, remaining - elapsed));
    }
    let charger = |id| {
        units
            .get(id)
            .ok()
            .filter(|(_, b)| b.site_id == site.id)
            .map(|(c, _)| c)
    };
    let lead = |id| handling.deployment(id).map_or(1., |(_, pose)| pose.side);
    let mark = |id, c: &Charger, work| {
        let releasing = c.connectors.jammed && !tech.is_charger_queued(id);
        let holding = holding.is_some_and(|(unit, ..)| unit == id);
        if (releasing || holding)
            && let Some(at) = handling.service_stance(id)
        {
            return Some((at.translation.xz(), at.rotation));
        }
        stand(&scene, site, c, work && !c.connectors.jammed, lead(id))
    };
    if let Some((_, id)) = hero.target()
        && charger(id).is_none()
    {
        hero.clear();
        *action = Action::Idle;
    }
    if !patrol.away
        && patrol.trip.is_none()
        && let Some((_, id)) = hero.target()
        && let Some(c) = charger(id)
    {
        let work = matches!(
            hero.activity,
            HeroActivity::Repairing
                | HeroActivity::Waiting
                | HeroActivity::Preparing
                | HeroActivity::Assisting
        );
        if let Some((position, facing)) = stand(&scene, site, c, work, lead(id)) {
            let height = map.surface(&scene, site).height(position);
            pose.translation = vec3(position.x, height, position.y);
            pose.rotation = facing;
            patrol.away = true;
        }
    }
    let current = pose.translation.xz();
    if let Some(target) = patrol.next.take() {
        let (goal, facing) = match target {
            Target::Unit(id, repair) => {
                let Some((goal, rotation)) =
                    charger(id).and_then(|c| mark(id, c, repair.is_some()))
                else {
                    return;
                };
                (goal, Some(rotation))
            }
            Target::Point(goal) => (goal, None),
        };
        let floor = map.surface(&scene, site);
        if let Some(route) = floor.path(current, goal) {
            hero.clear();
            patrol.sidestep.clear();
            patrol.notice = None;
            patrol.trip = Some(Trip {
                target,
                goal,
                facing,
                route,
                refresh: 0.,
                revision: site.grid.revision,
            });
            patrol.away = true;
        } else {
            patrol.notify("No walking route here");
            patrol.choosing = true;
        }
    }
    let dt = if build.is_open {
        elapsed * clock.speed.visual_multiplier()
    } else {
        elapsed * 3.
    };
    // Disconnect before walking away. A recall immediately revokes all
    // work credit, even if the probe is still visible on its way down.
    let service = hero.target().map(|(_, id)| id).filter(|&id| {
        !mode.group_photo
            && matches!(
                hero.activity,
                HeroActivity::Preparing | HeroActivity::Repairing | HeroActivity::Assisting
            )
            && charger(id).is_some_and(|c| !c.connectors.jammed)
    });
    if let Some(panel) = &mut patrol.panel
        && Some(panel.unit) != service
    {
        if hero.guards(site.id, panel.unit) && !mode.group_photo && !helping {
            panel.reach = (panel.reach - dt / 1.05).max(0.);
            let unit = panel.unit;
            let lowering = panel.reach > 0.;
            if hero.activity == HeroActivity::Guarding
                && charger(unit).is_some_and(|c| c.current_fault.is_none())
                && patrol.restored.is_none()
            {
                patrol.restored = Some((unit, 2.3));
            }
            if lowering {
                *action = Action::Idle;
                return;
            }
        }
        patrol.panel = None;
    }
    let Some(trip) = &mut patrol.trip else {
        // Leave the guard post for the actual point of work. A connector
        // on a long vehicle can be several metres past the cabinet.
        if dt > 0.
            && !mode.group_photo
            && let Some((_, id)) = hero.target()
            && let Some(c) = charger(id)
        {
            let work = service == Some(id) || c.connectors.jammed;
            if let Some((goal, facing)) = mark(id, c, work) {
                let floor = map.surface(&scene, site);
                let rescue = handling.service_stance(id).is_some();
                // Clear the holster while the customer is getting out.
                // In Follow both people must move on the same clock.
                let dt = if rescue && !c.connectors.jammed && mode.follow.enabled {
                    dt * 0.41
                } else if !work && !rescue && handling.deployment(id).is_some() {
                    dt.max(handling.delta.min(0.24))
                } else {
                    dt
                };
                patrol.recheck -= dt;
                if current != goal
                    && (patrol.sidestep.first() != Some(&goal) || patrol.recheck <= 0.)
                {
                    let mut open = floor.clone();
                    open.traffic(&traffic, &drivers, &handling);
                    patrol.sidestep = open.path(current, goal).unwrap_or_default();
                    patrol.recheck = 0.54;
                } else if current == goal {
                    patrol.sidestep.clear();
                }
                let p = walk::step(current, &mut patrol.sidestep, STEP_SPEED * dt);
                let y = pose.translation.y;
                let height = y + (floor.height(p) - y).clamp(-dt * 0.65, dt * 0.65);
                pose.translation = vec3(p.x, height, p.y);
                let step = p - current;
                let yaw = if step.length_squared() > 1e-7 && p.distance(goal) > 0.26 {
                    Quat::from_rotation_y(step.x.atan2(step.y))
                } else {
                    facing
                };
                pose.rotation = pose.rotation.slerp(yaw, 1. - (-10. * dt).exp());
                if p.distance_squared(goal) > 0.0001 {
                    *action = Action::Walk;
                    return;
                }
                if rescue {
                    *action = Action::Idle;
                    return;
                }
                if service == Some(id)
                    && pose.rotation.dot(facing).abs() > 0.998
                    && let Some(slot) = c.grid_position
                {
                    let base = equipment::mounting(&scene, site, slot);
                    let target = crate::live::charger::instruments::reader(equipment::model_for(c));
                    let panel = patrol.panel.get_or_insert(Panel {
                        unit: id,
                        reader: base.mul_transform(Transform::from_translation(target)),
                        reach: 0.,
                    });
                    panel.reach = (panel.reach + dt / 1.35).min(1.);
                }
            }
        }
        let next = match hero.activity {
            HeroActivity::Preparing | HeroActivity::Repairing => Action::Repair,
            HeroActivity::Assisting => Action::Assist,
            HeroActivity::Idle => Action::Idle,
            _ => Action::Guard,
        };
        if *action != next {
            *action = next;
        }
        return;
    };
    if trip.target.unit().is_some_and(|id| charger(id).is_none()) {
        patrol.trip = None;
        patrol.notify("Charger no longer available");
        *action = Action::Idle;
        return;
    }
    // The two guests pose alongside the operator for a group picture.
    // Keep the route and re-check traffic when the player lets them go.
    if mode.group_photo {
        *action = Action::Idle;
        trip.refresh = 0.;
        return;
    }
    if dt <= 0. {
        return;
    }
    let floor = map.surface(&scene, site);
    trip.refresh -= dt;
    if trip.revision != site.grid.revision {
        trip.revision = site.grid.revision;
        if floor.path(current, trip.goal).is_none() {
            patrol.trip = None;
            patrol.notify("Route closed by construction");
            *action = Action::Idle;
            return;
        }
        trip.refresh = 0.;
    }
    if trip.refresh <= 0. {
        // Replan around live vehicle envelopes, or yield if traffic
        // temporarily closes an aisle. Never teleport through a queue.
        let mut open = floor.clone();
        open.traffic(&traffic, &drivers, &handling);
        trip.route = open.path(current, trip.goal).unwrap_or_default();
        trip.refresh = 0.54;
    }
    if trip.route.is_empty() {
        *action = Action::Idle;
        return;
    }
    let p = walk::step(current, &mut trip.route, dt * WALK_SPEED);
    let travel = p - current;
    if travel.length_squared() > 1e-7 {
        let facing = Quat::from_rotation_y(travel.x.atan2(travel.y));
        pose.rotation = pose.rotation.slerp(facing, 1. - (-11. * dt).exp());
    }
    let h = floor.height(p);
    let y = pose.translation.y + (h - pose.translation.y).clamp(-0.65 * dt, 0.65 * dt);
    pose.translation = vec3(p.x, y, p.y);
    *action = Action::Walk;
    if !trip.route.is_empty() {
        return;
    }
    pose.translation.y = h;
    let arrived = patrol.trip.take().unwrap();
    *action = Action::Idle;
    match arrived.target {
        Target::Point(goal) => {
            patrol.away = goal.distance(super::entrance(&scene, site).xz()) > 0.01;
            if !patrol.away {
                pose.rotation = Quat::from_rotation_y(HOST_YAW);
            }
        }
        Target::Unit(id, repair) => {
            if handling.service_stance(id).is_none() {
                pose.rotation = arrived.facing.unwrap();
            }
            if let Some(quote) = repair
                && let Some(c) = charger(id)
                && c.current_fault == Some(quote.fault)
                && c.fault_occurred_at == quote.occurred_at
                && HeroAssignment::quote(site, c).is_some_and(|q| q <= quote.price)
            {
                hero.assign_repair(site.id, id);
            } else {
                hero.assign(site.id, id);
            }
            *action = Action::Guard;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs_tiled::prelude::tiled;
    use kilowatt_tycoon::{
        data::tiled_loader::{
            build_site_grid_from_map, extract_template_from_map, parse_archetype,
        },
        resources::{ChargerPadType, SiteArchetype},
    };

    #[test]
    fn from_the_sidewalk_to_all_82_cabinets_with_dry_feet() {
        let mut count = 0;
        for name in [
            "01_first_street",
            "02_quick_charge_express",
            "03_central_fleet_plaza",
            "04_scooter_alley",
            "05_breakwater_marina",
        ] {
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("assets/maps/{name}.tmx"));
            let map = tiled::Loader::new().load_tmx_map(source).unwrap();
            let template = extract_template_from_map(&map).unwrap();
            let layout = template.initial_layout.unwrap();
            let mut site = SiteState::new(
                SiteId(1),
                parse_archetype(&template.archetype).unwrap(),
                template.name,
                template.grid_capacity_kva,
                template.popularity,
                template.challenge_level,
                template.grid_size.into(),
            );
            site.grid =
                build_site_grid_from_map(&map, layout.entry_pos.unwrap(), layout.exit_pos.unwrap());
            let scene = Scene {
                active: true,
                site: Some(site.id),
                center: site.world_offset()
                    + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height),
            };
            for (x, y) in site.grid.get_parking_bays() {
                site.grid.place_charger(x, y, ChargerPadType::L2).unwrap();
            }
            let entrance = super::super::entrance(&scene, &site).xz();
            let gate = |(x, y)| {
                scene
                    .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                    .xz()
            };
            let floor = Floor::new(&scene, &site);
            if site.archetype == SiteArchetype::Marina {
                assert!(
                    floor.path(entrance, vec2(-6., -16.)).is_none(),
                    "cannot stand on a boat"
                );
                assert!(
                    floor.path(entrance, vec2(-8.18, -17.)).is_some(),
                    "walk on the pier"
                );
                assert!(
                    floor.path(entrance, vec2(12., -34.)).is_none(),
                    "cannot walk into fairway"
                );
            }
            for (i, j, _) in site.grid.get_charger_bays() {
                let (x, y) = site
                    .grid
                    .get_tile(i, j)
                    .unwrap()
                    .linked_charger_pad
                    .unwrap();
                let c = Charger {
                    grid_position: Some((x, y)),
                    ..default()
                };
                for work in [false, true] {
                    let goal = stand(&scene, &site, &c, work, 1.).unwrap().0;
                    let other = stand(&scene, &site, &c, false, -1.).unwrap().0;
                    let route = floor.path(other, goal).expect("access from far corner");
                    let mut last = other;
                    let mut length = 0.;
                    for p in route.into_iter().rev() {
                        assert!(floor.clear(last, p), "blocked corner {name} {x},{y}");
                        length += last.distance(p);
                        last = p;
                    }
                    assert!(length < 1.45 * 1.90, "move before the fastest exit");
                    if work {
                        // Repeat the rescue with the bay occupied all the way
                        // to the stop, including long fleet noses and the pier.
                        use kilowatt_tycoon::{components::VehicleType::*, resources::TileContent};
                        let (kind, variant) = match site.archetype {
                            SiteArchetype::FleetDepot => (Bus, None),
                            SiteArchetype::ScooterHub => (Motorcycle, None),
                            SiteArchetype::Marina => {
                                if site.grid.get_content(i, j) == TileContent::BoatSlip {
                                    (Speedboat, None)
                                } else {
                                    (CamperVan, None)
                                }
                            }
                            _ => (Suv, Some(2)),
                        };
                        let mounting = equipment::mounting(&scene, &site, (x, y));
                        let z = 4. - traffic::fit(kind, variant).pull_in(false);
                        let yaw = if kind == CamperVan {
                            -std::f32::consts::FRAC_PI_2
                        } else {
                            0.
                        };
                        let pose = mounting.mul_transform(
                            Transform::from_xyz(0., 0., z)
                                .with_rotation(Quat::from_rotation_y(yaw)),
                        );
                        let mut occupied = floor.clone();
                        occupied.vehicle(kind, &pose);
                        // A clear approach to the cabinet doesn't guarantee
                        // a dry route to a front, rear or side inlet.
                        for &(vehicle, skin) in crate::live::handling::tests::FLEET {
                            let allowed = match site.archetype {
                                SiteArchetype::FleetDepot => {
                                    matches!(vehicle, Semi | Bus | Firetruck | Tractor | Pickup)
                                }
                                SiteArchetype::ScooterHub => {
                                    matches!(vehicle, Scooter | Motorcycle)
                                }
                                SiteArchetype::Marina => vehicle == kind,
                                _ => skin.is_some() || matches!(vehicle, Pickup | Tractor),
                            };
                            if !allowed {
                                continue;
                            }
                            for reversed in [false, true] {
                                if reversed && vehicle.footprint_length_tiles() > 1 {
                                    continue;
                                }
                                let z = 4. - traffic::fit(vehicle, skin).pull_in(reversed);
                                let yaw = if reversed { std::f32::consts::PI } else { yaw };
                                let body = mounting.mul_transform(
                                    Transform::from_xyz(0., -mounting.translation.y, z)
                                        .with_rotation(Quat::from_rotation_y(yaw))
                                        .with_scale(Vec3::splat(if skin.is_some() {
                                            traffic::CAR_SCALE
                                        } else {
                                            1.
                                        })),
                                );
                                let mut occupied = floor.clone();
                                occupied.vehicle(vehicle, &body);
                                // The short and long grips bound the whole
                                // handle family, including single-head AC.
                                for model in [1, 4] {
                                    let plan = crate::live::handling::Plan::new(
                                        body, vehicle, skin, model, mounting, None,
                                    );
                                    let plug = plan.service_stance().translation.xz();
                                    let mut occupied = occupied.clone();
                                    occupied.customer(
                                        plan.sample(plan.end, true).root.translation.xz(),
                                    );
                                    assert!(
                                        occupied.path(entrance, plug).is_some(),
                                        "inlet blocked by {vehicle:?}/{skin:?} at {name} {x},{y} {plug:?} body {:?} m{model} reverse={reversed}",
                                        body.translation
                                    );
                                    assert!(occupied.path(other, plug).is_some());
                                    assert!(
                                        occupied.path(plug, gate(site.grid.exit_pos)).is_some()
                                    );
                                }
                            }
                        }
                        assert!(
                            occupied.path(entrance, goal).is_some(),
                            "operator blocked by {kind:?} at {name} {x},{y}"
                        );
                        assert!(
                            occupied.path(gate(site.grid.entry_pos), goal).is_some(),
                            "crew entry {name} {x},{y}"
                        );
                        assert!(
                            occupied.path(goal, gate(site.grid.exit_pos)).is_some(),
                            "crew exit {name} {x},{y}"
                        );
                    }
                    let points = floor.path(entrance, goal).unwrap_or_else(|| {
                        panic!("{name} {x},{y} work={work} {entrance:?} to {goal:?}")
                    });
                    let mut previous = entrance;
                    for next in points.into_iter().rev() {
                        assert!(
                            floor.clear(previous, next),
                            "{name} {x},{y} {previous:?} to {next:?}"
                        );
                        previous = next;
                    }
                    assert_eq!(previous, goal);
                }
                count += 1;
            }
        }
        assert_eq!(count, 82);
    }
}
