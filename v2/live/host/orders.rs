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

#[derive(Resource, Default)]
pub(in crate::live) struct Patrol {
    site: Option<SiteId>,
    pub(in crate::live) choosing: bool,
    next: Option<Target>,
    trip: Option<Trip>,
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

    fn notify(&mut self, text: &'static str) {
        self.notice = Some((text, 2.5));
    }

    pub(super) fn status(&self, hero: &HeroAssignment) -> Option<String> {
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
            HeroActivity::Guarding => "On guard".into(),
            HeroActivity::Repairing => format!("Repairing   {:.0}%", 100. * hero.progress()),
            HeroActivity::Assisting => "Helping technician   ·   2×".into(),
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
        if present
            && !matches!(
                hero.activity,
                HeroActivity::Guarding | HeroActivity::NeedsFunds
            )
        {
            return format!("{}   ·   Recall", self.status(hero).unwrap_or_default());
        }
        if tech.is_charger_queued(entity) {
            if !present {
                return format!("Send {name} to help the tech   [H]");
            }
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
        || build.selected_tool != BuildTool::Select
        || mode.drawer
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

    fn surface(&mut self, scene: &Scene, site: &SiteState) -> &Floor {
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

fn stand(scene: &Scene, site: &SiteState, charger: &Charger, work: bool) -> Option<(Vec2, Quat)> {
    let base = equipment::mounting(scene, site, charger.grid_position?);
    let shape = crate::live::charger::size(equipment::model_for(charger));
    // Work from the corner across from the holstered lead. Leave a
    // second spot free in front of the cabinet for the technician.
    let offset = if work {
        vec3(-0.28, 0., shape.depth * 0.5 + 0.64)
    } else {
        vec3(-0.88, 0., 0.935)
    };
    let face = vec3(-shape.width * 0.21, 0., shape.depth * 0.5) - offset;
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
    mut hosts: Query<(&Host, &mut Transform, &mut Action)>,
    units: Query<(&Charger, &BelongsToSite)>,
    traffic: Res<traffic::Poses>,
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
    if patrol.site != Some(site.id)
        || clock.day_ending
        || !matches!(state.get(), AppState::Playing | AppState::Paused)
    {
        *patrol = Patrol {
            site: Some(site.id),
            ..default()
        };
        map.0 = None;
        hero.clear();
    }
    let Ok((host, mut pose, mut action)) = hosts.single_mut() else {
        return;
    };
    if clock.day_ending && host.site == site.id {
        pose.translation = super::entrance(&scene, site);
        pose.rotation = Quat::from_rotation_y(HOST_YAW);
        *action = Action::Idle;
        return;
    }
    if host.site != site.id || *state.get() != AppState::Playing {
        return;
    }
    let current = pose.translation.xz();
    let elapsed = time.delta_secs().min(0.15);
    if let Some((msg, remaining)) = patrol.notice {
        patrol.notice = (remaining > elapsed).then_some((msg, remaining - elapsed));
    }
    let charger = |id| {
        units
            .get(id)
            .ok()
            .filter(|(_, b)| b.site_id == site.id)
            .map(|(c, _)| c)
    };
    if let Some((_, id)) = hero.target()
        && charger(id).is_none()
    {
        hero.clear();
        *action = Action::Idle;
    }
    if let Some(target) = patrol.next.take() {
        let (goal, facing) = match target {
            Target::Unit(id, repair) => {
                let Some((goal, rotation)) =
                    charger(id).and_then(|c| stand(&scene, site, c, repair.is_some()))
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
    let Some(trip) = &mut patrol.trip else {
        let next = match hero.activity {
            HeroActivity::Repairing => Action::Repair,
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
        open.traffic(&traffic, &drivers);
        trip.route = open.path(current, trip.goal).unwrap_or_default();
        trip.refresh = 0.54;
    }
    if trip.route.is_empty() {
        *action = Action::Idle;
        return;
    }
    let mut budget = dt * 1.86;
    let mut p = current;
    while let Some(&waypoint) = trip.route.last() {
        let delta = waypoint - p;
        if delta.length() > budget {
            p += delta.normalize_or_zero() * budget;
            break;
        }
        budget -= delta.length();
        p = waypoint;
        trip.route.pop();
    }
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
            pose.rotation = arrived.facing.unwrap();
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
                    let goal = stand(&scene, &site, &c, work).unwrap().0;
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
