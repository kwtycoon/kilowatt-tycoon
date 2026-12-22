//! Send the selected operator on foot. The game only receives an assignment
//! after the visible model has reached the chosen charger. A redirect removes
//! the old guard immediately and never authorizes a repair at a new price.
use super::{motion::Action, walk::Floor, *};
use kilowatt_tycoon::ui::input::Interaction;
mod connected;
use crate::live::{
    cart::{Haul, Stop},
    equipment, traffic,
};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, FaultType, Hacker, HackerPhase, HackerTarget, Robber,
        RobberPhase,
    },
    resources::{
        CartStop, GameClock, GameState, HeroActivity, HeroAssignment, RepairRequestRegistry, Spare,
        TechnicianState,
    },
};

#[derive(Component, Copy, Clone, Eq, PartialEq)]
pub(in crate::live) enum Order {
    Move,
    Unit,
    Help(Entity, Entity),
    Intercept,
    Cancel,
    Stop,
    Recall,
}

const RUN_SPEED: f32 = 3.2;

/// A manual stride only lives for one frame. A held pointer steers without
/// creating a route or treating the charger under it as an assignment.
#[derive(Clone, Copy)]
pub(in crate::live) enum Stride {
    Keys { axis: Vec2, run: bool },
    Pointer { ray: Ray3d, following: bool },
}

impl Stride {
    fn step(self, feet: Vec3, orbit: &Orbit, dt: f32) -> (Vec2, Action) {
        match self {
            Self::Keys { axis, run } => {
                let heading = Quat::from_rotation_y(orbit.yaw) * vec3(axis.x, 0., axis.y);
                let (speed, action) = if run {
                    (RUN_SPEED, Action::Run)
                } else {
                    (WALK_SPEED, Action::Walk)
                };
                (heading.xz().normalize_or_zero() * speed * dt, action)
            }
            Self::Pointer { ray, following } => {
                // In Hero view the pointer is a direction from screen centre.
                // Measuring it from the moving body would feed camera lag back
                // into steering. On the map, aim at the ground by the feet.
                let centre = if following { orbit.focus } else { feet };
                let budget = RUN_SPEED * dt;
                let step = if ray.direction.y < -0.001 && ray.origin.y > centre.y {
                    let t = (centre.y - ray.origin.y) / ray.direction.y;
                    let offset = (ray.get_point(t) - centre).xz();
                    let distance = if following {
                        // A small neutral zone at every zoom level.
                        if offset.length() < 0.018 * orbit.distance {
                            0.
                        } else {
                            budget
                        }
                    } else {
                        // Never overshoot a fixed point, even on a slow frame.
                        budget.min((offset.length() - 0.15).max(0.))
                    };
                    offset.normalize_or_zero() * distance
                } else {
                    // Looking up past the horizon still means run forward.
                    ray.direction.xz().normalize_or_zero() * budget
                };
                (step, Action::Run)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    Point(Vec2),
    Locker,
    Park(Entity),
    Unit(Entity, Option<RepairQuote>),
}

/// A new failure of the same kind during the walk still needs a new quote.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::live) struct RepairQuote {
    fault: FaultType,
    occurred_at: Option<f32>,
    price: f32,
}

impl RepairQuote {
    /// A free restart of the current software fault at the cabinet.
    fn restart(c: &Charger) -> Option<Self> {
        let fault = c.current_fault.filter(|_| HeroAssignment::can_restart(c))?;
        (!c.is_restarting()).then_some(Self {
            fault,
            occurred_at: c.fault_occurred_at,
            price: 0.,
        })
    }

    /// A software fault is power-cycled, not repaired.
    pub(in crate::live) fn restarts(&self) -> bool {
        !self.fault.requires_technician()
    }

    fn current(
        site: &SiteState,
        id: Entity,
        c: &Charger,
        requests: &RepairRequestRegistry,
        session: Option<&kilowatt_tycoon::network::Session>,
    ) -> Option<Self> {
        let fault = c.current_fault?;
        let mut price = HeroAssignment::quote(site, c)?;
        // A technician may already have bought this part on a previous attempt.
        let paid = if let Some(session) = session {
            let lot = session
                .displayed_frame()?
                .sites
                .iter()
                .find(|s| s.id == site.id.0)?;
            let index = lot
                .outlets
                .iter()
                .position(|o| Some(o.pad) == c.grid_position)?;
            lot.incidents
                .get(index)?
                .is_some_and(|incident| lot.property.prepaid_parts.contains(&incident))
        } else {
            requests
                .active_for_charger(id)
                .is_some_and(|r| r.matches_charger(c, site.id) && r.dispatch_costs_recorded)
        };
        if paid {
            price = 0.;
        }
        Some(Self {
            fault,
            occurred_at: c.fault_occurred_at,
            price,
        })
    }
}

/// The inspector and both input paths use the same offer. A disabled
/// purchase must never redirect the operator or revoke an existing post.
#[derive(bevy::ecs::system::SystemParam)]
pub(in crate::live) struct Orders<'w> {
    pub(in crate::live) tech: Res<'w, TechnicianState>,
    pub(in crate::live) hero: Res<'w, HeroAssignment>,
    pub(in crate::live) game: Res<'w, GameState>,
    requests: Res<'w, RepairRequestRegistry>,
    session: Option<Res<'w, kilowatt_tycoon::network::Session>>,
}

impl Orders<'_> {
    /// A failed technician visit waits for the player to send another.
    pub(in crate::live) fn awaiting_approval(&self, entity: Entity, charger: &Charger) -> bool {
        if let Some(session) = &self.session {
            return session.awaiting_repair_approval(charger.grid_position);
        }
        self.requests
            .awaiting_approval()
            .any(|r| r.charger_entity == entity)
    }
}

impl Orders<'_> {
    /// The connected station's hero has this fault in hand.
    pub(in crate::live) fn operator_helping(&self, charger: &Charger) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.operator_helping(charger.grid_position))
    }

    /// The solo price of sending the technician again after a failed visit.
    pub(in crate::live) fn return_price(
        &self,
        entity: Entity,
        sites: &MultiSiteManager,
        profile: &PlayerProfile,
    ) -> Option<f32> {
        let request = self.requests.active_for_charger(entity)?;
        kilowatt_tycoon::systems::return_visit_price(request, &self.tech, sites, profile)
    }
}

#[derive(Clone, Copy)]
pub(in crate::live) enum UnitOrder {
    Recall(&'static str),
    Guard,
    Release,
    TechnicianAssigned,
    Garage,
    BringCart,
    Restock(Spare),
    Repair(RepairQuote),
    /// Power-cycle a software fault at the cabinet. Free, and it works
    /// without a network connection.
    Restart(RepairQuote),
    Short {
        price: f32,
        missing: rust_decimal::Decimal,
    },
}

impl UnitOrder {
    pub(in crate::live) fn title(self, kind: CharacterKind) -> String {
        let name = call_sign(kind);
        match self {
            Self::Recall(reason) => format!("Recall {name}   ·   {reason}"),
            Self::Guard => format!("Send {name} to guard   [H]"),
            Self::Release => format!("Send {name} to free cable   [H]"),
            Self::TechnicianAssigned => "Technician assigned".into(),
            Self::Garage => format!("Garage with {name}   [H]"),
            Self::BringCart => format!("Bring cart with {name}   [H]"),
            Self::Restock(part) => format!("Restock {}   [H]", part.name().to_lowercase()),
            Self::Repair(quote) => format!("Repair with {name}   ·   ${:.0}   [H]", quote.price),
            Self::Restart(_) => format!("Send {name} to restart   [H]"),
            Self::Short { missing, .. } => format!(
                "{name}   ·   {} short for parts",
                kilowatt_tycoon::ui::statement_dollars(missing)
            ),
        }
    }
}

impl Target {
    fn unit(self) -> Option<Entity> {
        match self {
            Target::Point(_) | Target::Locker => None,
            Target::Park(id) | Target::Unit(id, _) => Some(id),
        }
    }
}

struct Trip {
    target: Target,
    haul: Option<Haul>,
    travel: walk::Travel,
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
    layout_revision: u64,
    pub(in crate::live) choosing: bool,
    pub(in crate::live) cart: cart_pins::Handles,
    pub(super) cart_hint: Option<String>,
    pub(in crate::live) transfer: Option<crate::live::cart::Transfer>,
    pub(super) redirect: bool,
    next: Option<Target>,
    interruption: Option<kilowatt_tycoon::network::Order>,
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
    fn recall(&mut self, connected: bool, entrance: Vec2) {
        if connected {
            self.next = None;
            self.interruption = Some(kilowatt_tycoon::network::Order::Recall);
        } else {
            self.next = Some(Target::Point(entrance));
        }
    }

    pub(in crate::live) fn restocking(&self) -> bool {
        self.trip
            .as_ref()
            .is_some_and(|t| t.target == Target::Locker)
    }

    pub(in crate::live) fn walking_to(&self, entity: Entity) -> bool {
        self.trip
            .as_ref()
            .is_some_and(|t| t.target.unit() == Some(entity))
    }

    pub(in crate::live) fn destination(&self) -> Option<Vec2> {
        self.trip
            .as_ref()
            .map(|t| t.haul.as_ref().map_or(t.goal, Haul::goal))
    }

    pub(super) fn directions(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.trip.iter().flat_map(|t| {
            t.haul
                .as_ref()
                .map_or(&t.route, |h| &h.path)
                .iter()
                .rev()
                .copied()
        })
    }

    pub(super) fn journey(&self, at: Vec2, units: &Query<&Charger>) -> Option<String> {
        let trip = self.trip.as_ref()?;
        if let Some(h) = &trip.haul {
            return Some(h.label().into());
        }
        let distance = walk::length(at, &trip.route);
        if trip.route.is_empty() {
            return Some("Waiting for a clear path".into());
        }
        let bay = trip
            .target
            .unit()
            .and_then(|id| units.get(id).ok())
            .and_then(|c| c.id.strip_prefix("chg_"));
        let job = match (trip.target, bay) {
            (Target::Unit(_, _), Some(bay)) if self.freeing_plug => {
                format!("Free plug at bay {bay}")
            }
            (Target::Unit(_, None), Some(bay)) => format!("Guard bay {bay}"),
            (Target::Unit(_, Some(q)), Some(bay)) if q.restarts() => format!("Restart bay {bay}"),
            (Target::Unit(_, Some(_)), Some(bay)) => format!("Repair bay {bay}"),
            _ => "Walking".into(),
        };
        Some(format!("{job}   ·   {:.0} m", distance.ceil()))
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
            if let Some(h) = &trip.haul {
                return Some(h.label().into());
            }
            return Some(match trip.target {
                Target::Park(_) | Target::Locker => "Moving the cart".into(),
                Target::Point(_) => "Moving".into(),
                Target::Unit(_, Some(q)) if q.restarts() => "On the way to restart".into(),
                Target::Unit(_, Some(_)) => "On the way to repair".into(),
                Target::Unit(_, None) => "On the way to guard".into(),
            });
        }
        Some(match hero.activity {
            HeroActivity::Idle if self.away => self.message().unwrap_or("Standing by").into(),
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
            HeroActivity::Repairing if hero.restarting() => format!(
                "Restarting cabinet   {}%",
                equipment::repair_percent(hero.progress())
            ),
            HeroActivity::Repairing => format!(
                "Repairing   {}%",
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
        orders: &Orders,
    ) -> UnitOrder {
        let hero = &orders.hero;
        let tech = &orders.tech;
        if self.walking_to(entity) {
            return UnitOrder::Recall("On the way");
        }
        let present = hero.guards(site.id, entity);
        if c.connectors.callout.is_some() || tech.is_charger_queued(entity) {
            if orders.session.is_some() && c.connectors.jammed && !present {
                return UnitOrder::TechnicianAssigned;
            }
            return if present
                && tech.active_charger() == Some(entity)
                && tech.status() == kilowatt_tycoon::resources::TechStatus::Repairing
            {
                UnitOrder::Recall("Watching")
            } else if present {
                UnitOrder::Recall("On guard")
            } else {
                UnitOrder::Guard
            };
        }
        if present
            && !matches!(
                hero.activity,
                HeroActivity::Guarding | HeroActivity::NeedsFunds
            )
        {
            return UnitOrder::Recall(if c.connectors.jammed {
                "Stop helping"
            } else if hero.restarting() {
                "Stop restart"
            } else {
                "Stop repair"
            });
        }
        if c.connectors.jammed {
            return if present {
                UnitOrder::Recall("On guard")
            } else {
                UnitOrder::Release
            };
        }
        if orders.session.is_none()
            && c.current_fault.is_some()
            && kilowatt_tycoon::systems::garage::eligible(c)
        {
            return UnitOrder::Garage;
        }
        if let Some(quote) = RepairQuote::restart(c) {
            return UnitOrder::Restart(quote);
        }
        if let Some(quote) =
            RepairQuote::current(site, entity, c, &orders.requests, orders.session.as_deref())
        {
            if let Some(missing) = orders.game.ledger.shortfall(quote.price) {
                return UnitOrder::Short {
                    price: quote.price,
                    missing,
                };
            }
            if let Some(part) = Spare::for_fault(quote.fault) {
                if !site.parts_cart.has(part) {
                    return if self.restocking() {
                        UnitOrder::Recall("Restocking")
                    } else {
                        UnitOrder::Restock(part)
                    };
                }
                if !site.parts_cart.at(c.grid_position) {
                    return UnitOrder::BringCart;
                }
            }
            return UnitOrder::Repair(quote);
        }
        if present {
            UnitOrder::Recall("On guard")
        } else {
            UnitOrder::Guard
        }
    }
}

pub(in crate::live) fn call_sign(kind: CharacterKind) -> &'static str {
    kind.call_sign()
}

pub(super) fn install(app: &mut App) {
    if app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        app.add_systems(
            PostUpdate,
            connected::project.after(super::place).before(advance),
        );
    }
    app.init_resource::<Patrol>()
        .init_resource::<MapCache>()
        .add_systems(
            Update,
            order
                .after(crate::live::navigation::read)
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
                .run_if(states::solo_play)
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
    (build, energy, garage): (
        Res<BuildState>,
        Res<EnergyView>,
        Res<crate::live::garage::Garage>,
    ),
    mut selected: ResMut<SelectedChargerEntity>,
    units: Query<(Entity, &Charger, &BelongsToSite)>,
    mut patrol: ResMut<Patrol>,
    orders: Orders,
    threats: Query<(Option<&Robber>, Option<&Hacker>, Option<&HackerTarget>)>,
    drivers: Query<&kilowatt_tycoon::components::ConnectorOperation>,
) {
    let hero = &orders.hero;
    patrol.redirect = false;
    let Some(site) = sites.active_site() else {
        return;
    };
    if garage.active.is_some() {
        return;
    }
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
            && !orders.tech.is_charger_queued(id)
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
    let busy = matches!(
        hero.activity,
        HeroActivity::Repairing | HeroActivity::Preparing
    ) || patrol.freeing_plug;
    use crate::live::navigation::CartGesture;
    let cart = mode.nav.frame.cart;
    let locker = |p| patrol.cart.locker.is_some_and(|r| r.contains(p));
    let key_r = keys.just_pressed(KeyCode::KeyR)
        && !mode.manage
        && !mode.view_controls
        && !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ])
        && (patrol.choosing || !site.parts_cart.full());
    let tap_locker =
        patrol.choosing && pointer.just_pressed && pointer.screen_position.is_some_and(locker);
    if cart.is_some() || key_r || tap_locker {
        *pointer = default();
        let target = match cart {
            _ if key_r || tap_locker => Some(Target::Locker),
            Some(CartGesture::Hold(at) | CartGesture::Drop(at)) if locker(at) => {
                Some(Target::Locker)
            }
            Some(CartGesture::Hold(at) | CartGesture::Drop(at)) => {
                let target = projection.active().and_then(|camera| {
                    let pads = || {
                        units.iter().filter_map(|(id, c, b)| {
                            if b.site_id != site.id {
                                return None;
                            }
                            let (x, y) = c.grid_position?;
                            Some((id, site.world_offset() + SiteGrid::grid_to_world(x, y)))
                        })
                    };
                    camera
                        .charger_at(at, pads())
                        .or_else(|| picker.covered(camera.ray(at)?))
                        .or_else(|| picker.pick(camera.ray(at)?))
                        .or_else(|| {
                            pads()
                                .filter_map(|(id, p)| {
                                    let distance = camera.screen(p.extend(0.), 1.)?.distance(at);
                                    (distance < 26.).then_some((id, distance))
                                })
                                .min_by(|a, b| a.1.total_cmp(&b.1))
                                .map(|(id, _)| id)
                        })
                });

                target
                    .filter(|id| {
                        units.get(*id).is_ok_and(|(_, c, b)| {
                            b.site_id == site.id && !site.parts_cart.at(c.grid_position)
                        })
                    })
                    .map(Target::Park)
            }
            _ => None,
        };
        if matches!(cart, Some(CartGesture::Hold(_))) {
            patrol.cart_hint = match target {
                _ if busy => Some("Hands full".into()),
                Some(Target::Locker) => Some(
                    if site.parts_cart.full() {
                        "Already full"
                    } else {
                        "Restock"
                    }
                    .into(),
                ),
                Some(Target::Park(id)) => units
                    .get(id)
                    .ok()
                    .map(|(_, c, _)| format!("Bay {:02}", crate::live::garage::number(c))),
                _ => None,
            };
            return;
        }
        if busy {
            patrol.notify("Hands full   ·   Recall to leave the job");
            return;
        }
        // A tap selects the cart tool. Parking never authorizes a repair
        // or starts a guard, even if the charger has a detected fault.
        if cart.is_some() {
            selected.0 = None;
        }
        match target {
            Some(Target::Locker) if site.parts_cart.full() => patrol.notify("Cart already full"),
            Some(Target::Locker) if patrol.restocking() => {}
            Some(to) => {
                patrol.next = Some(to);
                patrol.choosing = false;
            }
            None => {
                patrol.choosing = true;
                patrol.notify("Drag the cart to a charger or the locker");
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
    if cmd == Some(Order::Stop) {
        // If the operator arrived while the button was down, leave the
        // new post intact. Stopping a walk must never become a recall.
        if patrol.trip.take().is_some() {
            if mode.connected {
                patrol.next = None;
                patrol.interruption = Some(kilowatt_tycoon::network::Order::Stop);
            }
            patrol.notice = None;
        }
        return;
    }
    if cmd == Some(Order::Recall) {
        patrol.recall(mode.connected, super::entrance(&scene, site).xz());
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
        match patrol.command(id, c, site, &orders) {
            UnitOrder::Recall(_) => {
                patrol.recall(mode.connected, super::entrance(&scene, site).xz())
            }
            UnitOrder::Guard | UnitOrder::Release => patrol.next = Some(Target::Unit(id, None)),
            UnitOrder::TechnicianAssigned => patrol.notify("Technician already assigned"),
            UnitOrder::BringCart => patrol.next = Some(Target::Park(id)),
            UnitOrder::Restock(_) => patrol.next = Some(Target::Locker),
            UnitOrder::Repair(quote) | UnitOrder::Restart(quote) => {
                patrol.next = Some(Target::Unit(id, Some(quote)))
            }
            UnitOrder::Short { .. } => patrol.notify("Not enough cash for parts"),
            UnitOrder::Garage => return, // The Garage owns eligible cable jobs.
        }
        patrol.choosing = false;
        return;
    }
    // The hero view stays attached after a destination is picked. On
    // the map Shift-click issues one order without arming the Hero tool.
    let with_hero = visit.meeting() && !visit.toggle;
    let shortcut = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let directing = with_hero || shortcut && !mode.view_controls;
    if (with_hero || patrol.choosing || shortcut)
        && !mode.manage
        && !mode.view_controls
        && !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ])
    {
        let walk = crate::live::navigation::direction(&keys, false);
        let stride = if with_hero && walk != Vec2::ZERO {
            Some(Stride::Keys {
                axis: walk,
                run: shortcut,
            })
        } else {
            mode.nav
                .frame
                .steering
                .and_then(|at| projection.active()?.ray(at))
                .map(|ray| Stride::Pointer {
                    ray,
                    following: with_hero,
                })
        };
        if let Some(stride) = stride {
            if busy {
                patrol.notify("Hands full   ·   Recall to leave the job");
            } else {
                mode.nav.frame.stride = Some(stride);
            }
            *pointer = default();
            return;
        }
    }
    if !(patrol.choosing || directing)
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
    *pointer = GamePointer::default();
    if directing && busy {
        patrol.notify("Hands full   ·   Recall to leave the job");
        return;
    }
    patrol.redirect = with_hero;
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
        .or_else(|| picker.covered(ray))
        .or_else(|| picker.pick(ray))
        .filter(|id| units.contains(*id));
    if let Some(id) = target {
        if mode.connected
            && orders.tech.is_charger_queued(id)
            && units.get(id).is_ok_and(|(_, c, _)| c.connectors.jammed)
        {
            patrol.choosing = false;
            patrol.notify("Technician already assigned");
            return;
        }
        // A map tap is always free. For parts, first open the inspector
        // with the actual quote and wait for the explicit repair action.
        if let Ok((_, c, _)) = units.get(id)
            && !c.connectors.jammed
            && HeroAssignment::quote(site, c).is_some()
            && !orders.tech.is_charger_queued(id)
        {
            selected.0 = Some(id);
            patrol.choosing = false;
            let notice = match patrol.command(id, c, site, &orders) {
                UnitOrder::Short { .. } => "Not enough cash for parts",
                UnitOrder::Garage => "Open Garage to inspect the cable",
                UnitOrder::BringCart => "Bring the cart before approving the repair",
                UnitOrder::Restock(part) => part.missing(),
                _ => "Choose Repair to approve the parts cost",
            };
            patrol.notify(notice);
            return;
        }
        patrol.next = Some(Target::Unit(id, None));
    } else if let Some(world) = camera.world_at(cursor) {
        patrol.next = Some(Target::Point(scene.map(world).xz()));
    } else {
        return;
    }
    patrol.choosing = false;
}

#[derive(Resource, Default)]
pub(in crate::live) struct MapCache(Option<(SiteId, u64, Floor)>);

impl MapCache {
    pub(super) fn cached(&self) -> Option<&Floor> {
        self.0.as_ref().map(|(_, _, floor)| floor)
    }

    pub(in crate::live) fn surface(&mut self, scene: &Scene, site: &SiteState) -> &Floor {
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

#[derive(Clone, Copy, Debug)]
pub(super) enum Post {
    Work,
    Guard(f32),
    Observe,
}

pub(super) fn stand(
    scene: &Scene,
    site: &SiteState,
    charger: &Charger,
    post: Post,
) -> Option<(Vec2, Quat)> {
    let base = equipment::mounting(scene, site, charger.grid_position?);
    let (offset, face) = match post {
        Post::Work => {
            let shape = crate::live::charger::size(equipment::model_for(charger));
            let at = vec3(-0.28, 0., shape.depth * 0.5 + 0.64);
            (at, vec3(-shape.width * 0.21, 0., shape.depth * 0.5) - at)
        }
        Post::Guard(lead) => (guard_post(lead), vec3(0.95 * lead, 0., 0.65)),
        // Step to the outside of the pad before the technician arrives.
        // The holster, cable loop and the reader stay in the worker's reach.
        Post::Observe => (vec3(-1.32, 0., 0.635), vec3(1., 0., 0.28)),
    };
    Some((
        base.transform_point(offset).xz(),
        base.rotation * Quat::from_rotation_y(face.x.atan2(face.z)),
    ))
}

/// Only a change to the static lot may displace an unattended cart.
/// A sold cabinet leaves it on the ground. A new obstacle nudges it onto
/// the closest reachable patch, keeping the stock and the operator apart.
fn parking_after_build(scene: &Scene, site: &SiteState, floor: &Floor) -> Option<CartStop> {
    use kilowatt_tycoon::resources::TileContent;
    let sold = match site.parts_cart.stop {
        CartStop::Bay((x, y)) => site.grid.get_content(x, y) != TileContent::ChargerPad,
        CartStop::Parked { .. } => false,
        _ => return None,
    };
    let stop = Stop::current(scene, site, floor);
    let entry = super::entrance(scene, site).xz();
    let p = stop.cart.translation.xz();
    if floor.path(entry, stop.feet).is_some()
        && (matches!(stop.address, CartStop::Bay(_)) && !sold || floor.clear(p, p))
    {
        return sold.then(|| Stop::loose(stop.cart));
    }
    let point = floor.step_aside(entry, p).unwrap_or(entry);
    let yaw = stop.cart.rotation.to_euler(EulerRot::YXZ).0;
    Some(CartStop::Parked { point, yaw })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(in crate::live) fn advance(
    scene: Res<Scene>,
    mut sites: ResMut<MultiSiteManager>,
    (clock, time, build, orbit): (Res<GameClock>, Res<Time>, Res<BuildState>, Single<&Orbit>),
    mode: Res<ViewMode>,
    state: Res<State<AppState>>,
    mut hosts: Query<(&Host, &mut Transform, &mut Action, &mut Visibility)>,
    garage: Res<crate::live::garage::Garage>,
    units: Query<(&Charger, &BelongsToSite)>,
    traffic: Res<traffic::Poses>,
    handling: Res<crate::live::handling::Handling>,
    (tech, requests, actors, workers): (
        Res<TechnicianState>,
        Res<RepairRequestRegistry>,
        Res<crate::live::people::Actors>,
        Query<(Entity, &kilowatt_tycoon::components::Technician)>,
    ),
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
    // A quote does not authorize moving the cart or finishing a prior
    // order in the background. Resume that trip when the quote is closed.
    if garage.active.as_ref().is_some_and(|s| s.briefing) {
        return;
    }
    if garage.active.is_none()
        && (patrol.site != Some(site.id) || patrol.layout_revision != site.grid.revision)
        && let Some(stop) = parking_after_build(&scene, site, map.surface(&scene, site))
    {
        sites.active_site_mut().unwrap().parts_cart.stop = stop;
        if patrol.trip.as_ref().is_some_and(|t| t.haul.is_some()) {
            patrol.trip = None;
            patrol.notify("Cart moved clear of construction");
        }
    }
    let site = sites.active_site().unwrap();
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
        patrol.transfer = s.transfer();
        *action = if patrol.transfer.is_some() {
            Action::Idle
        } else if s.pushing_cart() {
            Action::Push
        } else if s.running() {
            Action::Run
        } else if s.travelling() || s.stepping() {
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
    // A paid worker owns the service camera. The operator can still
    // patrol the live lot, but must not stand in the technician's shot.
    if garage
        .active
        .as_ref()
        .is_some_and(|s| s.work().tech && !s.briefing)
    {
        *visible = Visibility::Hidden;
        patrol.in_garage = true;
    } else if std::mem::take(&mut patrol.in_garage) {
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
    let post = |id, work| {
        if work {
            Post::Work
        } else if let Some((_, pose)) = handling.deployment(id) {
            // During a vehicle visit stay opposite the deployed cable.
            Post::Guard(pose.side)
        } else if tech.active_charger() == Some(id) {
            Post::Observe
        } else {
            Post::Guard(1.)
        }
    };
    let mark = |id, c: &Charger, work| {
        let releasing = c.connectors.jammed && !tech.is_charger_queued(id);
        let holding = holding.is_some_and(|(unit, ..)| unit == id);
        if (releasing || holding)
            && let Some(at) = handling.service_stance(id)
        {
            return Some((at.translation.xz(), at.rotation));
        }
        stand(&scene, site, c, post(id, work && !c.connectors.jammed))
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
            HeroActivity::Repairing | HeroActivity::Waiting | HeroActivity::Preparing
        );
        if let Some((position, facing)) = stand(&scene, site, c, post(id, work)) {
            let height = map.surface(&scene, site).height(position);
            pose.translation = vec3(position.x, height, position.y);
            pose.rotation = facing;
            patrol.away = true;
        }
    }
    if patrol.layout_revision != site.grid.revision {
        patrol.layout_revision = site.grid.revision;
        // Construction takes effect immediately, even with the day paused.
        // Only a changed static footprint can displace the operator. Moving
        // traffic still waits or detours and never causes a relocation.
        let here = pose.translation.xz();
        let floor = map.surface(&scene, site);
        if hero.target().is_none() && !patrol.in_garage && !floor.clear(here, here) {
            let entrance = super::entrance(&scene, site).xz();
            let mut open = floor.clone();
            open.traffic(&traffic, &drivers, &handling);
            let p = open.step_aside(entrance, here).unwrap_or(entrance);
            pose.translation = vec3(p.x, floor.height(p), p.y);
            patrol.away = p.distance(entrance) > 0.01;
            patrol.sidestep.clear();
            patrol.notify("Stepped clear of construction");
            *action = Action::Idle;
        }
    }
    patrol.transfer = None;
    let current = pose.translation.xz();
    if let Some(target) = patrol.next.take() {
        let floor = map.surface(&scene, site);
        let delivery = |to: Stop| {
            let from = Stop::current(&scene, site, floor);
            (to.feet, None, Some(Haul::new(from, to, site.parts_cart)))
        };
        let (goal, facing, haul) = match target {
            Target::Locker => delivery(Stop::locker(&scene, site)),
            Target::Park(id) => {
                let Some(pad) = charger(id).and_then(|c| c.grid_position) else {
                    return;
                };
                if site.parts_cart.at(Some(pad)) {
                    return;
                }
                delivery(Stop::bay(pad, equipment::mounting(&scene, site, pad)))
            }
            Target::Unit(id, repair) => {
                let Some((goal, rotation)) =
                    charger(id).and_then(|c| mark(id, c, repair.is_some()))
                else {
                    return;
                };
                (goal, Some(rotation), None)
            }
            Target::Point(goal) => (goal, None, None),
        };
        let first = haul.as_ref().map_or(goal, Haul::goal);
        if let Some(route) = floor.path(current, first)
            && (haul.is_none() || floor.path(first, goal).is_some())
        {
            hero.clear();
            patrol.sidestep.clear();
            patrol.notice = None;
            patrol.trip = Some(Trip {
                target,
                haul,
                travel: walk::Travel::new(walk::Travel::REPAIR),
                goal,
                facing,
                route,
                refresh: 0.,
                revision: site.grid.revision,
            });
            patrol.away = true;
        } else {
            patrol.notify("No walking route here");
            patrol.choosing = !patrol.redirect;
        }
    }
    let dt = if build.is_open {
        elapsed * clock.speed.visual_multiplier()
    } else {
        elapsed * 3.
    };
    // Direct movement shares the footprint, traffic, elevations and clock
    // of a routed order. A blocked first step leaves a guard posted.
    if let Some(stride) = mode.nav.frame.stride
        && dt > 0.
        && !patrol.freeing_plug
        && holding.is_none()
        && !matches!(
            hero.activity,
            HeroActivity::Preparing | HeroActivity::Repairing
        )
        && mode.photo.is_none()
        && garage.active.is_none()
        && !mode.follow.enabled
    {
        let (delta, gait) = stride.step(pose.translation, &orbit, dt);
        let mut floor = map.surface(&scene, site).clone();
        floor.traffic(&traffic, &drivers, &handling);
        let p = floor.slide(current, delta);
        if p.distance_squared(current) > 1e-8 {
            hero.clear();
            patrol.trip = None;
            patrol.panel = None;
            patrol.notice = None;
            patrol.sidestep.clear();
            patrol.away = true;
            move_body(&mut pose, current, p, floor.height(p), dt);
            *action = gait;
            return;
        }
        if patrol.trip.is_none() && hero.target().is_none() {
            *action = Action::Idle;
            return;
        }
    }
    // Disconnect before walking away. A recall immediately revokes all
    // work credit, even if the probe is still visible on its way down.
    let service = hero.target().map(|(_, id)| id).filter(|&id| {
        matches!(
            hero.activity,
            HeroActivity::Preparing | HeroActivity::Repairing
        ) && charger(id).is_some_and(|c| !c.connectors.jammed)
    });
    if let Some(panel) = &mut patrol.panel
        && Some(panel.unit) != service
    {
        if hero.guards(site.id, panel.unit) && !helping {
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
    let freeing_plug = patrol.freeing_plug;
    let Some(trip) = &mut patrol.trip else {
        // Leave the guard post for the actual point of work. A connector
        // on a long vehicle can be several metres past the cabinet.
        if dt > 0.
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
                } else if !work
                    && tech.active_charger() == Some(id)
                    && let Some((worker, _)) = workers.iter().find(|(_, t)| t.target_charger == id)
                    && let Some(at) = actors.exterior.get(&worker)
                    && let towards = at.translation.xz() - p
                    && (0.25..3.).contains(&towards.length())
                {
                    // Follow the technician from the guard post, leaving
                    // the door and tools to the person doing the work.
                    Quat::from_rotation_y(towards.x.atan2(towards.y))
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
            HeroActivity::Guarding
                if hero
                    .target()
                    .is_some_and(|(_, id)| tech.active_charger() == Some(id))
                    && tech.status() == kilowatt_tycoon::resources::TechStatus::Repairing =>
            {
                Action::Observe
            }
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
    if dt <= 0. {
        return;
    }
    let floor = map.surface(&scene, site);
    trip.refresh -= dt;
    if trip.revision != site.grid.revision {
        trip.revision = site.grid.revision;
        if floor.path(current, trip.goal).is_none()
            || trip
                .haul
                .as_ref()
                .is_some_and(|h| floor.path(current, h.goal()).is_none())
        {
            patrol.trip = None;
            patrol.notify("Route closed by construction");
            *action = Action::Idle;
            return;
        }
        trip.refresh = 0.;
    }
    if let Some(haul) = &mut trip.haul {
        let mut cart = site.parts_cart;
        let done = haul.advance(
            elapsed,
            walk::TravelView::Lot(dt / elapsed),
            &mut pose,
            &mut cart,
            floor,
            |open| open.traffic(&traffic, &drivers, &handling),
        );
        let transfer = haul.transfer();
        *action = if haul.pushing() {
            Action::Push
        } else if haul.moving() {
            Action::Run
        } else {
            Action::Idle
        };
        if done {
            let loading = trip.target == Target::Locker;
            patrol.trip = None;
            patrol.notify(if loading {
                "Cart restocked"
            } else {
                "Cart parked at the bay"
            });
        }
        patrol.transfer = transfer;
        if site.parts_cart != cart {
            sites.active_site_mut().unwrap().parts_cart = cart;
        }
        return;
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
    let response = matches!(trip.target, Target::Unit(_, Some(_))) || freeing_plug;
    let speed = if response {
        walk::service_speed(walk::length(current, &trip.route))
    } else {
        WALK_SPEED
    };
    let budget = if matches!(trip.target, Target::Unit(_, Some(_))) {
        trip.travel.budget(
            elapsed,
            walk::length(current, &trip.route),
            speed,
            walk::TravelView::Lot(dt / elapsed),
        )
    } else {
        dt * speed
    };
    let p = walk::step(current, &mut trip.route, budget);
    let h = floor.height(p);
    move_body(&mut pose, current, p, h, dt);
    *action = if speed > WALK_SPEED + 0.4 {
        Action::Run
    } else {
        Action::Walk
    };
    if !trip.route.is_empty() {
        return;
    }
    pose.translation.y = h;
    let arrived = patrol.trip.take().unwrap();
    *action = Action::Idle;
    match arrived.target {
        Target::Locker | Target::Park(_) => {}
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
            // A restart needs no parts or cart, only the same software fault.
            if let Some(quote) = repair
                && let Some(c) = charger(id)
                && c.current_fault == Some(quote.fault)
                && c.fault_occurred_at == quote.occurred_at
                && (RepairQuote::restart(c) == Some(quote)
                    || site.parts_cart.at(c.grid_position)
                        && Spare::for_fault(quote.fault).is_none_or(|p| site.parts_cart.has(p))
                        && RepairQuote::current(site, id, c, &requests, None)
                            .is_some_and(|q| q.price <= quote.price))
            {
                hero.assign_repair(site.id, id);
            } else {
                hero.assign(site.id, id);
            }
            *action = Action::Guard;
        }
    }
}

fn move_body(pose: &mut Transform, current: Vec2, p: Vec2, h: f32, dt: f32) {
    let travel = p - current;
    if travel.length_squared() > 1e-7 {
        let facing = Quat::from_rotation_y(travel.x.atan2(travel.y));
        pose.rotation = pose.rotation.slerp(facing, 1. - (-11. * dt).exp());
    }
    let y = pose.translation.y + (h - pose.translation.y).clamp(-0.65 * dt, 0.65 * dt);
    pose.translation = vec3(p.x, y, p.y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs_tiled::tiled;
    use kilowatt_tycoon::{
        data::tiled_loader::{
            build_site_grid_from_map, extract_template_from_map, parse_archetype,
        },
        resources::{ChargerPadType, SiteArchetype},
    };

    fn point_at(view: &Orbit, target: Vec3, following: bool) -> Stride {
        Stride::Pointer {
            ray: Ray3d::new(view.eye(), Dir3::new(target - view.eye()).unwrap()),
            following,
        }
    }

    #[test]
    fn a_hero_quote_preserves_the_last_cent_and_allows_free_work_in_debt() {
        let mut game = GameState::default();
        game.ledger.reset(199.99);
        let missing = game.ledger.shortfall(200.).unwrap();
        let offer = UnitOrder::Short {
            price: 200.,
            missing,
        };
        assert!(
            offer
                .title(CharacterKind::Raccoon)
                .contains("$0.01 short for parts")
        );
        game.ledger.reset(200.);
        assert!(game.ledger.shortfall(200.).is_none());
        game.ledger.reset(-1.);
        assert!(game.ledger.shortfall(0.).is_none());
    }

    #[test]
    fn a_software_fault_sends_the_hero_to_restart_for_free_even_offline() {
        use bevy::ecs::system::RunSystemOnce;
        use kwt_engine::rf::LinkState;

        let mut world = World::new();
        world.init_resource::<TechnicianState>();
        world.init_resource::<HeroAssignment>();
        world.init_resource::<GameState>();
        world.init_resource::<RepairRequestRegistry>();
        world.resource_mut::<GameState>().ledger.reset(0.);
        let site = authored_site(SiteArchetype::ParkingLot);
        let id = world.spawn_empty().id();
        let mut c = Charger {
            current_fault: Some(FaultType::PaymentError),
            fault_occurred_at: Some(12.),
            link: LinkState::Offline,
            ..default()
        };
        let offer = |world: &mut World, c: Charger| {
            let site = site.clone();
            world
                .run_system_once(move |orders: Orders| {
                    Patrol::default().command(id, &c, &site, &orders)
                })
                .unwrap()
        };
        let UnitOrder::Restart(quote) = offer(&mut world, c.clone()) else {
            panic!("a software fault offers a restart");
        };
        assert!(quote.restarts() && quote.price == 0.);
        assert_eq!(
            UnitOrder::Restart(quote).title(CharacterKind::Mallard),
            "Send Mallard to restart   [H]"
        );
        // A remote restart already running needs no visit.
        c.restart = Some(kwt_engine::faults::Restart {
            action: kwt_engine::charger::RemoteAction::SoftReboot,
            remaining_secs: 1.,
            total_secs: 2.,
            clears: true,
            automatic: false,
        });
        assert!(matches!(offer(&mut world, c.clone()), UnitOrder::Guard));
        // Hardware still needs parts, not a restart.
        c.restart = None;
        c.current_fault = Some(FaultType::GroundFault);
        assert!(!matches!(offer(&mut world, c), UnitOrder::Restart(_)));
    }

    #[test]
    fn service_run_shortens_the_trip_and_walks_the_last_step() {
        for fps in [10., 30., 60.] {
            let mut path = vec![vec2(12., -8.), vec2(12., 0.)];
            let mut feet = Vec2::ZERO;
            let mut time = 0.;
            let mut speed = 0.;
            while !path.is_empty() {
                let left = walk::length(feet, &path);
                speed = walk::service_speed(left);
                if left > 1.5 {
                    assert!(speed >= RUN_SPEED);
                }
                feet = walk::step(feet, &mut path, speed / fps);
                time += 1. / fps;
                assert!(time < 0.55 * 20. / WALK_SPEED);
            }
            assert_eq!(feet, vec2(12., -8.));
            assert_eq!(speed, WALK_SPEED);
        }
    }

    #[test]
    fn running_matches_camera_axes_even_when_the_camera_trails_the_hero() {
        for (yaw, pitch, distance) in [(0., 0.09, 2.25), (1.4, 0.61, 7.8), (-2.4, 1.46, 32.)] {
            let view = Orbit {
                yaw,
                pitch,
                distance,
                focus: vec3(6., 1.2, -8.),
                ..default()
            };
            let feet = view.focus + vec3(1., -0.96, -0.6);
            let at_rest = point_at(&view, view.focus, true);
            assert_eq!(at_rest.step(feet, &view, 0.2).0, Vec2::ZERO);
            for axis in [Vec2::X, -Vec2::Y, Vec2::ONE] {
                let direction = Quat::from_rotation_y(yaw) * vec3(axis.x, 0., axis.y);
                let pointer = point_at(&view, view.focus + direction, true);
                let (run, action) = pointer.step(feet, &view, 0.4);
                let (keys, _) = Stride::Keys { axis, run: true }.step(feet, &view, 0.4);
                let (walk, _) = Stride::Keys { axis, run: false }.step(feet, &view, 0.4);
                assert_eq!(action, Action::Run);
                assert!(run.distance(keys) < 1e-4);
                assert!((run.length() - 0.4 * RUN_SPEED).abs() < 1e-5);
                assert!(walk.length() < run.length());
                assert_eq!(pointer.step(feet, &view, 0.).0, Vec2::ZERO);
            }
        }
    }

    #[test]
    fn map_run_stops_at_the_pointer_without_oscillating_or_reversing_at_the_horizon() {
        let view = Orbit {
            focus: Vec3::ZERO,
            distance: 12.,
            pitch: 0.8,
            ..default()
        };
        let mut feet = vec3(5., 0.15, -3.);
        let target = feet + Vec3::X * 0.5;
        let aim = point_at(&view, target, false);
        let (delta, _) = aim.step(feet, &view, 0.45);
        assert!(delta.distance(vec2(0.35, 0.)) < 1e-5);
        feet += vec3(delta.x, 0., delta.y);
        assert!(aim.step(feet, &view, 0.45).0.length() < 1e-5);
        let sky = point_at(&view, view.eye() + vec3(0., 1., -1.), true);
        let (forward, _) = sky.step(feet, &view, 0.1);
        assert!(forward.distance(-Vec2::Y * RUN_SPEED * 0.1) < 1e-5);
    }

    fn authored_site(kind: SiteArchetype) -> SiteState {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(kind.map_path());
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
        site
    }

    fn scene_for(site: &SiteState) -> Scene {
        Scene {
            active: true,
            site: Some(site.id),
            center: site.world_offset()
                + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height),
        }
    }

    #[test]
    fn the_fleet_fence_opens_at_the_pedestrian_gate() {
        let site = authored_site(SiteArchetype::FleetDepot);
        let scene = scene_for(&site);
        let start = super::super::entrance(&scene, &site).xz();
        let floor = Floor::new(&scene, &site);
        let across = Vec2::X * 5.;
        assert!(floor.clear(start, start + across));
        let fence = start + Vec2::Y * 4.;
        assert!(!floor.clear(fence, fence + across));
        assert!(floor.slide(fence, across).x < -60.);
    }

    #[test]
    fn frostpeak_walkers_use_the_ploughed_crossing_and_an_open_meeting_point() {
        let mut site = authored_site(SiteArchetype::Frostpeak);
        let scene = scene_for(&site);
        let floor = Floor::new(&scene, &site);
        let start = super::super::entrance(&scene, &site).xz();
        assert!(floor.clear(vec2(2., 3.), vec2(2., 34.)));
        assert!(!floor.clear(vec2(-1., 27.), vec2(-1., 31.)));
        assert!(floor.path(start, vec2(-1., 31.)).is_some());

        let count = |site: &SiteState| {
            let mut n = 0;
            let at = |x, y| scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
            crate::live::terrain::snowbanks(&site.grid, at, |_| n += 1);
            n
        };
        let before = count(&site);
        site.grid.place_transformer(1, 7, 500.).unwrap();
        assert_eq!(count(&site), before - 1);
        site.grid.sell(2, 8).unwrap();
        assert_eq!(count(&site), before);

        site.grid.place_transformer(10, 8, 500.).unwrap();
        let built = Floor::new(&scene, &site);
        let home = super::super::entrance(&scene, &site).xz();
        assert!(!built.clear(start, start));
        assert!(built.clear(home, home));
        let locker = Stop::locker(&scene, &site);
        assert!(built.path(home, locker.feet).is_some());
        let here = built.step_aside(home, start).unwrap();
        assert!(built.path(here, home).is_some());
        site.grid.sell(10, 8).unwrap();
        assert_eq!(super::super::entrance(&scene, &site).xz(), start);
    }

    #[test]
    fn walk_straight_onto_the_lawn_until_a_transformer_occupies_it() {
        let mut site = SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "Front lawn".into(),
            500.,
            80.,
            1,
            (16, 13),
        );
        site.grid = SiteGrid::new(16, 13);
        let scene = scene_for(&site);
        let start = super::super::entrance(&scene, &site).xz();
        let on_grass = start + Vec2::X * 5.;
        site.parts_cart.stop = CartStop::Parked {
            point: on_grass,
            yaw: 0.,
        };
        let beyond = start + Vec2::X * 12.;
        let mut map = MapCache::default();
        let floor = map.surface(&scene, &site);
        assert_eq!(floor.path(start, on_grass).unwrap(), [on_grass]);
        assert!(floor.slide(start, beyond - start).distance(beyond) < 0.001);
        assert!((floor.height(on_grass) - 0.049).abs() < 0.001);
        site.grid.place_transformer(0, 8, 500.).unwrap();
        let floor = map.surface(&scene, &site);
        assert!(floor.path(start, on_grass).is_none());
        assert!(floor.slide(start, beyond - start).x < -32.);
        let Some(CartStop::Parked { point, .. }) = parking_after_build(&scene, &site, floor) else {
            panic!("cart stuck inside transformer");
        };
        assert!(point.distance(on_grass) < 4. && floor.path(start, point).is_some());
        let relocated = floor.step_aside(start, on_grass).unwrap();
        assert!(floor.clear(relocated, relocated));
        assert!(relocated.distance(on_grass) < 4.);
        assert!(floor.path(relocated, start).is_some());
        let detour = floor
            .path(start, beyond)
            .expect("walk around the transformer");
        assert!(detour.len() > 1);
        site.grid.sell(1, 9).unwrap();
        let floor = map.surface(&scene, &site);
        assert_eq!(floor.path(start, beyond).unwrap(), [beyond]);
        assert!(floor.slide(start, beyond - start).distance(beyond) < 0.001);
    }

    #[test]
    fn canal_street_crossings_and_shop_fronts_leave_a_walkable_curb() {
        use kilowatt_tycoon::helpers::footpaths::curb;
        let site = authored_site(SiteArchetype::Curbside);
        let scene = scene_for(&site);
        let floor = Floor::new(&scene, &site);
        let center = |x, y| {
            scene
                .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                .xz()
        };
        let entrance = super::super::entrance(&scene, &site).xz();
        for y in [1, site.grid.entry_pos.1 - 1] {
            // Cross between the bollards, a metre in from each curb.
            assert!(
                floor.clear(center(5, y) + Vec2::X, center(10, y) - Vec2::X),
                "crossing at y={y}"
            );
            for (x, side) in [(5, 1.), (10, -1.)] {
                let start = center(x, y) + Vec2::X * side;
                assert_eq!(floor.height(start), curb::TOP);
                assert!(floor.reachable(entrance, start));
                let at = |p| floor.clear(p, p);
                assert!(!at(center(x, y) + curb::POST * vec2(side, 1.)));
                assert!(!at(center(x, 6) + Vec2::X * side * curb::PLANTER_X));
                assert!(!at(center(x, 4) + curb::LAMP * vec2(side, 1.)));
                assert!(!at(center(x, 5) - Vec2::X * side));
                let walk = center(x, 5) + Vec2::X * side;
                assert!(floor.path(start, walk).is_some());
                assert_eq!(floor.height(walk), curb::TOP);
            }
        }
    }

    #[test]
    fn from_the_sidewalk_to_all_cabinets_with_dry_feet() {
        use kilowatt_tycoon::resources::TileContent;
        let mut count = 0;
        let mut covered = [0; 2];
        let mut layouts = Vec::new();
        for &kind in SiteArchetype::all_variants() {
            let name = kind.display_name();
            let mut site = authored_site(kind);
            for (x, y) in site.grid.get_parking_bays() {
                let unit = if site.archetype == SiteArchetype::Dirtworks {
                    ChargerPadType::DCFC350
                } else {
                    ChargerPadType::L2
                };
                site.grid.place_charger(x, y, unit).unwrap();
            }
            count += site.grid.get_charger_bays().len();
            crate::live::garage::verify_service_routes(&scene_for(&site), &site);
            // At Fleet Plaza the two facing rows cannot both be roofed
            // at once. Exercise each side in a legal installation.
            let mut opposite = site.clone();
            let mut covers = Vec::new();
            for (x, y) in site.grid.get_parking_bays() {
                if matches!(
                    site.grid.get_content(x, y),
                    TileContent::ParkingBayNorth | TileContent::ParkingBaySouth
                ) {
                    covers.push(site.grid.preview_photovoltaic_canopy_at(x, y).unwrap());
                }
            }
            covers.sort_by_key(|c| c.anchor_bay_pos);
            for cover in covers {
                let (x, y) = cover.anchor_bay_pos;
                let lot = if site
                    .grid
                    .photovoltaic_canopies
                    .iter()
                    .any(|c| c.overlaps_canopy(&cover))
                {
                    &mut opposite
                } else {
                    &mut site
                };
                lot.grid.place_photovoltaic_canopy(x, y).unwrap();
            }
            layouts.push((name, site));
            if !opposite.grid.photovoltaic_canopies.is_empty() {
                layouts.push((name, opposite));
            }
        }
        for (name, site) in layouts {
            let scene = scene_for(&site);
            crate::live::garage::verify_service_routes(&scene, &site);
            let entrance = super::super::entrance(&scene, &site).xz();
            let gate = |(x, y)| {
                scene
                    .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                    .xz()
            };
            let floor = Floor::new(&scene, &site);
            floor.check_buildable(&scene, &site, entrance);
            let sidewalk = floor.slide(entrance, vec2(0.9, -1.));
            assert!(sidewalk.y < entrance.y - 0.95, "blocked entrance on {name}");
            assert!(floor.clear(entrance, sidewalk));
            let mut traffic = floor.clone();
            traffic.customer(entrance - Vec2::Y * 2.);
            let stop = traffic.slide(entrance, -Vec2::Y * 5.);
            assert!(
                (0.5..1.85).contains(&(entrance.y - stop.y)),
                "cannot walk through a customer at {name}"
            );
            if site.archetype == SiteArchetype::Marina {
                let dock = vec2(-8.18, -17.);
                for delta in [vec2(4., 0.), vec2(-4., 0.), vec2(0., -20.)] {
                    let edge = floor.slide(dock, delta);
                    assert!(
                        floor.clear(dock, edge)
                            && (edge.x - dock.x).abs() < 0.76
                            && edge.y >= -19.61
                    );
                }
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
                let guard = stand(&scene, &site, &c, Post::Guard(1.)).unwrap().0;
                let observer = stand(&scene, &site, &c, Post::Observe).unwrap().0;
                let service = stand(&scene, &site, &c, Post::Work).unwrap().0;
                if site.grid.canopy_at_charger_pad(x, y).is_some() {
                    match site.grid.get_content(i, j) {
                        TileContent::ParkingBayNorth => covered[0] += 1,
                        TileContent::ParkingBaySouth => covered[1] += 1,
                        _ => panic!("unexpected covered bay at {name} {i},{j}"),
                    }
                    let frame = equipment::mounting(&scene, &site, (x, y));
                    let post = crate::live::bay::PV_POST;
                    for side in [-1., 1.] {
                        let edge = frame
                            .transform_point(vec3(side * (post.x + 0.3), 0., post.y))
                            .xz();
                        assert!(!floor.clear(edge, edge), "column at {name} {x},{y}");
                    }
                }
                assert!(floor.clear(guard, observer), "step aside {name} {x},{y}");
                assert!(service.distance(observer) > 1.);
                for (work, goal) in [(false, guard), (true, service)] {
                    let other = stand(&scene, &site, &c, Post::Guard(-1.)).unwrap().0;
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
                        use kilowatt_tycoon::components::VehicleType::*;
                        let bay = site.grid.get_content(i, j);
                        let (kind, variant) = match site.archetype {
                            SiteArchetype::FleetDepot => (Bus, None),
                            SiteArchetype::Dirtworks => (HaulTruck, None),
                            SiteArchetype::ScooterHub => (Motorcycle, None),
                            SiteArchetype::Frostpeak if bay == TileContent::SledBay => {
                                (Snowmobile, None)
                            }
                            SiteArchetype::Marina => {
                                if bay == TileContent::BoatSlip {
                                    (Speedboat, None)
                                } else {
                                    (CamperVan, None)
                                }
                            }
                            _ => (Suv, Some(2)),
                        };
                        let mounting = equipment::mounting(&scene, &site, (x, y));
                        let z = 4. - traffic::fit(kind, variant).pull_in(false);
                        let yaw = if kind.pulls_through() {
                            -std::f32::consts::FRAC_PI_2
                        } else {
                            0.
                        };
                        let pose = mounting.mul_transform(
                            Transform::from_xyz(0., 0., z)
                                .with_rotation(Quat::from_rotation_y(yaw)),
                        );
                        sightline::check_bay(&scene, &site, &c, mounting, (kind, pose));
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
                                SiteArchetype::Dirtworks => vehicle.is_quarry(),
                                SiteArchetype::Frostpeak => {
                                    matches!(vehicle, Sedan | Crossover | Suv | Snowmobile)
                                        && bay.accepts_vehicle(vehicle)
                                }
                                _ => skin.is_some() || matches!(vehicle, Pickup | Tractor),
                            };
                            if !allowed {
                                continue;
                            }
                            for reversed in [false, true] {
                                if reversed
                                    && (vehicle.footprint_length_tiles() > 1
                                        || vehicle.pulls_through())
                                {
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
                                for model in [if vehicle.is_quarry() { 2 } else { 1 }, 4] {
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
            }
        }
        assert_eq!(count, 102);
        assert_eq!(covered, [16, 64], "exercise both PV row orientations");
    }
}
