//! A live work area on the selected pad. The shared simulation still owns
//! power, visits, incidents, billing, and the time of day.
use super::{Orbit, Scene, ViewMode, charger::garage as cabinet, equipment, host};
use bevy::{
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    ui::UiSystems,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{Charger, Driver, RemoteAction},
    events::RemoteActionRequestEvent,
    helpers::GamePointer,
    resources::{
        BuildState, BuildTool, CharacterKind, GameSpeed, PlayerProfile, SelectedChargerEntity,
        TutorialState,
    },
    save::{CompanySaves, SaveAction},
    states::{self, AppState, SetupStep},
    systems::{BlockingModal, GameSystemSet, garage::*},
    ui::{RadialMenuAction, RadialMenuButton},
};

pub(super) mod panel;
mod stage;
pub(super) use stage::Mechanic;
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, SystemSet)]
pub(super) struct ServiceCamera;
#[cfg(test)]
pub(super) use stage::verify_service_routes;
mod choices;
mod controls;
mod delivery;
mod leave;
use leave::PackMode;
pub(super) mod flow;
mod tool;
pub(super) use tool::Click;
mod hands;
mod overlay;
mod practice;
pub(super) mod shift;

#[derive(Component)]
pub(super) struct Open;
#[derive(Component)]
pub(super) struct Callout;

/// The inspection bench can send the exact selected head here.
#[derive(Resource, Default)]
pub(super) struct Garage {
    request: Option<flow::Request>,
    pub(super) active: Option<Session>,
}

impl Garage {
    pub(super) fn open_cable(&mut self, unit: Entity, head: usize) {
        self.request = Some(flow::Request::Cable(unit, head));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Component)]
pub(super) enum ButtonAction {
    Do(Action),
    Hero,
    BringCart,
    Restock,
    Hire,
    SendAway(Entity),
    AfterVisit,
    Guidance,
    PartsAndCosts,
    CustomizeCable,
    BackToQuote,
    Leave,
    Pause,
    Overview,
    BreakerView,
    Inspect(cabinet::Part),
    Return,
    Retry,
    Menu,
    Exit,
    Resume,
    Hold,
    Pack,
    PackAndLeave,
    Apply,
    Shift(i8),
    PutDown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Point {
    Equipment(cabinet::Part),
    Directory(panel::Part),
    Barricade,
    Cart,
    Cabinet,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    point: Point,
    action: ButtonAction,
    pos: Vec2,
    radius: f32,
    // Project the four corners, not just the centre. A tilted or zoomed
    // legend must never select the lever in the row above it.
    plate: Option<[Vec2; 4]>,
    /// Projected stroke from the resting grip to the other end of its arc.
    stroke: Option<Vec2>,
}

impl Target {
    fn plate_contains(self, p: Vec2) -> bool {
        let Some(corners) = self.plate else {
            return false;
        };
        let mut positive = false;
        let mut negative = false;
        for i in 0..4 {
            let cross = (corners[(i + 1) % 4] - corners[i]).perp_dot(p - corners[i]);
            positive |= cross > 0.;
            negative |= cross < 0.;
        }
        positive != negative
    }
}

#[derive(Clone, Copy)]
struct Drag {
    origin: Vec2,
    position: Vec2,
    dragged: bool,
    target: Option<Target>,
}

#[derive(Clone, Copy)]
struct SavedView {
    orbit: Orbit,
    speed: GameSpeed,
    paused: bool,
    selected: Option<Entity>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum QuotePage {
    Service,
    Parts,
    Customize,
}

pub(super) struct Session {
    order: Order,
    delivery: delivery::Delivery,
    leads: kilowatt_tycoon::components::LeadSet,
    model: usize,
    rating: f32,
    hold: Option<&'static str>,
    estimate: Option<ServiceCall>,
    affordable: bool,
    practice: bool,
    number: usize,
    pub(super) breakers: Vec<(usize, Circuit)>,
    board: panel::Layout,
    pub(super) electrical: electrical::Electrical,
    readings: panel::Readings,
    cut: bool,
    route_length: f32,
    distance_left: f32,
    travel: host::walk::Travel,
    worker: CharacterKind,
    tech_available: bool,
    retry: bool,
    pub(super) briefing: bool,
    pub(super) quote_page: QuotePage,
    pub(super) guided: bool,
    pub(super) module_kw: [f32; 3],
    pub(super) occupancy: BayStatus,
    reservation: Option<ServiceHold>,
    can_defer: bool,
    site_revenue_at_entry: f32,
    lot_extent: Vec2,
    before_overview: Option<(Option<cabinet::Part>, f32, f32, f32, bool)>,
    paused: bool,
    leave_prompt: bool,
    pack: PackMode,
    wide: bool,
    detail: Option<cabinet::Part>,
    chosen: bool,
    pub(super) breaker_close: bool,
    note: Option<(&'static str, f32)>,
    prior: SavedView,
    root: Entity,
    bay: Transform,
    pub(super) distribution: Transform,
    berth: bool,
    pub(super) worker_pose: Transform,
    approach: Option<stage::Approach>,
    exterior: Option<bool>,
    path: Vec<Vec2>,
    route_to: Option<Location>,
    route_check: f32,
    floor: host::walk::Floor,
    targets: Vec<Target>,
    hot: Option<Target>,
    drag: Option<Drag>,
    preview: Option<Work>,
    tool: Option<tool::Tool>,
    release: Option<tool::Release>,
    feedback: Option<Click>,
    catch: Option<(usize, f32)>,
    pitch: f32,
    yaw: f32,
    zoom: f32,
    /// Snapshots are start/end points for the accepted gesture.
    before: Work,
    ui_root: Entity,
    restore_focus: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) test_roll: Option<f32>,
}

impl Session {
    fn breaker_index(&self, c: Circuit) -> usize {
        self.work().board.index(c)
    }

    fn breaker_number(&self, c: Circuit) -> usize {
        self.breakers
            .get(self.breaker_index(c))
            .map_or(self.number, |&(n, _)| n)
    }

    fn circuit_name(&self, circuit: Circuit) -> String {
        match circuit {
            Circuit::Main if self.breakers.len() == 1 => {
                format!("Main   ·   Bay {:02}", self.number)
            }
            Circuit::Main => format!("Main   ·   All {} bays", self.breakers.len()),
            Circuit::Row(r) => {
                let range = self.work().board.range(circuit).expect("installed row");
                let first = self.breakers[range.start].0;
                let last = self.breakers[range.end - 1].0;
                if first == last {
                    format!("Row {}   ·   Bay {first:02}", r + 1)
                } else if last.checked_sub(first) == Some(range.len() - 1) {
                    format!("Row {}   ·   Bays {first:02}–{last:02}", r + 1)
                } else {
                    format!("Row {}   ·   {} bays", r + 1, range.len())
                }
            }
            _ => format!("Bay {:02}", self.breaker_number(circuit)),
        }
    }

    fn selection_message(&self) -> String {
        let w = self.work();
        let scope = self.circuit_name(w.circuit);
        let n = self.readings.at_risk;
        let warning = if w.feeds_ticket() {
            String::new()
        } else {
            format!(" Bay {:02} stays live.", self.number)
        };
        let impact = match n {
            0 if warning.is_empty() => "No active sessions.".to_owned(),
            0 => return format!("{scope}.{warning}"),
            _ => format!(
                "Stops {n} {} · {:.0} kW.",
                if n == 1 { "session" } else { "sessions" },
                self.readings.interrupted_kw
            ),
        };
        format!("{scope}. {impact}{warning}")
    }

    pub(super) fn panel_layout(&self) -> panel::Layout {
        self.board
    }

    pub(super) fn light_lead(&self) -> bool {
        self.model == 1
    }
    pub(super) fn work(&self) -> &Work {
        &self.order.work
    }
    pub(super) fn unit(&self) -> Entity {
        self.order.unit
    }
    pub(super) fn displayed_heads(&self) -> [Assembly; 2] {
        let w = self.work();
        let moving = matches!(
            w.last,
            Some(Action::Remove | Action::Fit | Action::FitProud | Action::Refit)
        );
        let edge = if w.last == Some(Action::Remove) {
            0.40
        } else {
            0.62
        };
        let state = if moving && w.progress() < edge {
            &self.before
        } else {
            w
        };
        state.slots.map(|s| s.assembly)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn marker(&self, button: ButtonAction) -> Option<Vec2> {
        if button == ButtonAction::Do(Action::CleanFilter) {
            return self.slide_stroke(button).map(|p| p.0);
        }
        self.targets
            .iter()
            .find(|t| t.action == button)
            .map(|t| t.pos)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn slide_stroke(&self, button: ButtonAction) -> Option<(Vec2, Vec2)> {
        let contact = if button == ButtonAction::Do(Action::CleanFilter) {
            ButtonAction::Do(Action::KnockFilter(0))
        } else {
            button
        };
        let t = self.targets.iter().find(|t| t.action == contact)?;
        let line = t.stroke?;
        if button == ButtonAction::Do(Action::CleanFilter) {
            let q = t.plate?;
            Some((q[0].midpoint(q[3]) + line * 0.09, line * 0.78))
        } else {
            Some((
                t.pos,
                if button == ButtonAction::BringCart {
                    line
                } else {
                    line * 0.77
                },
            ))
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn hire_quote(&self) -> Option<ServiceCall> {
        self.estimate.filter(|_| self.briefing && self.can_hire())
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn panel_load(&self) -> (f32, usize, f32) {
        let r = self.readings;
        (r.output_kw, r.at_risk, r.interrupted_kw)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn switch_stroke(&self) -> Option<(Vec2, Vec2)> {
        self.targets
            .iter()
            .find(|t| t.action == ButtonAction::Do(Action::Switch))
            .and_then(|t| Some((t.pos, t.stroke?)))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn printed_number(&self, circuit: Circuit) -> Option<Vec2> {
        let point = Point::Directory(panel::Part::Switch(self.breaker_index(circuit)));
        let plate = self.targets.iter().find(|t| t.point == point)?.plate?;
        Some(
            plate[0]
                .lerp(plate[1], 0.7)
                .midpoint(plate[3].lerp(plate[2], 0.7)),
        )
    }
    fn moving(&self) -> &Work {
        self.preview.as_ref().unwrap_or(self.work())
    }
    fn starting_pose(&self) -> &Work {
        if self.preview.is_some() {
            self.work()
        } else {
            &self.before
        }
    }
    fn locating(&self) -> bool {
        let w = self.work();
        w.location == Location::Bay
            && w.suspended
            && w.barriers
            && !w.off
            && !w.door
            && !w.serviced()
            && !self.packing()
            && !w.verified
            && !w.skipped_check()
            && w.status == Status::Working
            && w.remaining <= 0.
            && !self.travelling()
            && w.test == Test::Pending
    }
    fn can_inspect_breaker(&self) -> bool {
        let w = self.work();
        !self.leaving()
            && !self.wide
            && !self.travelling()
            && !self.paused
            && !self.briefing
            && w.location == Location::Panel
            && w.directory
            && w.status == Status::Working
            && (self.chosen || w.off)
            && w.remaining <= 0.
    }
    // Use the same compact quote for a ticket and a voluntary cable change.
    // Occupied bays still offer reservation and driver controls.
    fn cable_brief(&self) -> bool {
        self.briefing
            && !self.paused
            && self.occupancy == BayStatus::Free
            && self.work().power.task == ServiceTask::Cable
    }

    fn frame(&mut self) {
        self.breaker_close = false;
        self.pitch = 0.;
        self.yaw = 0.;
        self.zoom = 1.;
        self.drag = None;
        self.preview = None;
        self.tool = None;
        self.catch = None;
        self.hot = None;
        self.detail = None;
    }
    fn incident(&self) -> bool {
        matches!(self.work().status, Status::Incident(_))
    }
    fn fatal(&self) -> bool {
        self.work().status == Status::Incident(Incident::Fatal)
    }
    pub(super) fn travelling(&self) -> bool {
        !self.briefing && self.work().walking.is_some()
    }
    pub(super) fn running(&self) -> bool {
        if let Some(h) = &self.delivery.run {
            return h.fetching() && h.moving();
        }
        self.travelling()
            && !self.work().tech
            && !self.path.is_empty()
            && host::walk::service_speed(self.distance_left) > host::WALK_SPEED + 0.4
    }
    pub(super) fn walking_pose(&self) -> Option<Transform> {
        (!self.briefing && !self.work().tech).then_some(self.worker_pose)
    }
    pub(super) fn stepping(&self) -> bool {
        self.approach.is_some() && !self.travelling()
    }
    fn name(&self) -> &'static str {
        if self.work().tech {
            "Technician"
        } else {
            host::call_sign(self.worker)
        }
    }
    fn note(&mut self, msg: &'static str) {
        self.note = Some((msg, 3.6));
    }
    fn roll(&self) -> f32 {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(roll) = self.test_roll {
            return roll;
        }
        rand::random()
    }
}

pub(super) fn install(app: &mut App) {
    if !app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        practice::install(app);
        shift::install(app);
    }
    cabinet::install(app);
    panel::install(app);
    app.init_resource::<Garage>()
        .init_resource::<MorningWork>()
        .init_resource::<flow::ServiceFlow>()
        .add_systems(OnEnter(AppState::Loading), flow::reset)
        .add_systems(OnEnter(AppState::DayEnd), flow::end_day)
        .add_systems(
            Update,
            control
                .run_if(kilowatt_tycoon::states::solo_play)
                .after(super::workshop::control)
                .before(GameSystemSet::TimeUpdate)
                .before(GameSystemSet::BuildInput)
                .before(super::photo::toggle)
                .before(super::management::escape)
                .before(states::toggle_pause)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(
            PostUpdate,
            (stage::project.in_set(ServiceCamera), hands::perform)
                .chain()
                .after(super::sync_camera)
                .before(cabinet::animate)
                .before(panel::animate)
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            (
                overlay::refresh,
                overlay::station,
                overlay::paint,
                overlay::cart::update,
                overlay::needle,
                overlay::isolate,
            )
                .chain()
                .after(stage::project)
                .before(UiSystems::Prepare),
        )
        .add_systems(OnEnter(AppState::Loading), cleanup)
        .add_systems(OnEnter(AppState::MainMenu), cleanup)
        .add_systems(OnEnter(AppState::GameOver), cleanup);
}

type DispatchButton = (
    Changed<Interaction>,
    Without<flow::Choice>,
    Without<Open>,
    Without<host::Order>,
    Without<ButtonAction>,
);

#[derive(SystemParam)]
pub(super) struct Input<'w, 's> {
    practice: Option<Res<'w, practice::Practice>>,
    flow: ResMut<'w, flow::ServiceFlow>,
    remote: MessageWriter<'w, RemoteActionRequestEvent>,
    notice: Query<
        'w,
        's,
        (
            Ref<'static, Interaction>,
            &'static flow::Choice,
            &'static InheritedVisibility,
        ),
    >,
    energy: ResMut<'w, super::management::EnergyView>,
    keys: ResMut<'w, ButtonInput<KeyCode>>,
    pointer: ResMut<'w, GamePointer>,
    touches: Res<'w, Touches>,
    wheel: Res<'w, AccumulatedMouseScroll>,
    held: Query<'w, 's, (&'static Interaction, &'static ButtonAction)>,
    buttons: Query<'w, 's, (&'static Interaction, &'static ButtonAction), Changed<Interaction>>,
    inspect: Query<'w, 's, &'static Interaction, (With<Open>, Changed<Interaction>)>,
    unit_order: Query<'w, 's, (&'static Interaction, &'static host::Order), Changed<Interaction>>,
    dispatch: Query<'w, 's, (&'static mut Interaction, &'static RadialMenuButton), DispatchButton>,
    modal: Query<'w, 's, (), BlockingModal>,
    window: Single<'w, 's, &'static Window>,
    scale: Res<'w, UiScale>,
    clock: Res<'w, Time>,
    setup: Option<Res<'w, SetupStep>>,
    tutorial: Res<'w, TutorialState>,
    profile: Res<'w, PlayerProfile>,
    build: Res<'w, BuildState>,
    saves: Res<'w, CompanySaves>,
    weekly: Res<'w, kilowatt_tycoon::weekly::Weekly>,
    save: MessageWriter<'w, SaveAction>,
    severed: Query<'w, 's, (), With<kilowatt_tycoon::components::SeveredCable>>,
    hosts: Query<'w, 's, &'static Transform, With<host::Host>>,
    traffic: Res<'w, super::traffic::Poses>,
    handling: Res<'w, super::handling::Handling>,
}

pub(super) fn number(charger: &Charger) -> usize {
    charger
        .id
        .strip_prefix("chg_")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
        .max(1)
}

fn background_page() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().is_some_and(|w| {
            w.document()
                .is_some_and(|doc| doc.hidden() || kilowatt_tycoon::states::landing_visible(&doc))
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}
fn spawn_mechanic(commands: &mut Commands, s: &Session) {
    commands.spawn((
        stage::Mechanic,
        ChildOf(s.root),
        Transform::IDENTITY,
        kilowatt_tycoon::components::BelongsToSite::new(s.order.site),
    ));
}

fn cleanup(mut commands: Commands, mut garage: ResMut<Garage>) {
    if let Some(s) = garage.active.take() {
        commands.entity(s.root).try_despawn();
        commands.entity(s.ui_root).try_despawn();
    }
    garage.request = None;
}

#[allow(clippy::too_many_arguments)]
pub(super) fn control(
    mut commands: Commands,
    mut garage: ResMut<Garage>,
    mut input: Input,
    mut desk: Desk,
    mut models: stage::Models,
    scene: Res<Scene>,
    mut mode: ResMut<ViewMode>,
    mut orbit: Single<&mut Orbit>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut patrol: ResMut<host::Patrol>,
) {
    let Some(s) = garage.active.as_mut() else {
        let mut choice = None;
        let mut visible_time = 0.;
        if scene.active && input.modal.is_empty() && input.setup.is_none() {
            for (interaction, action, visible) in &input.notice {
                if !visible.get() {
                    continue;
                }
                if interaction.is_changed() && *interaction == Interaction::Pressed {
                    choice = Some(*action);
                }
                // The receipt is still waiting when the player stops
                // following the car or closes an inspector or a menu.
                if matches!(action, flow::Choice::Dismiss(_)) {
                    visible_time = input.clock.delta_secs();
                }
            }
        }
        let offer = input.flow.update(
            &mut desk,
            &mut mode,
            input.build.is_open,
            visible_time,
            choice,
        );
        let offer = offer.or_else(|| garage.request.take());
        let cable = matches!(offer, Some(flow::Request::Cable(..)));
        let request = match offer {
            Some(flow::Request::Enable(id)) => {
                input.remote.write(RemoteActionRequestEvent {
                    charger_entity: id,
                    action: RemoteAction::Enable,
                });
                return;
            }
            Some(flow::Request::Job(id, head) | flow::Request::Cable(id, head)) => Some((id, head)),
            None => None,
        };
        let pending = desk.pending();
        let shortcut = !mode.follow.enabled
            && ((input.keys.just_pressed(KeyCode::KeyH)
                && !input.keys.any_pressed([
                    KeyCode::ShiftLeft,
                    KeyCode::ShiftRight,
                    KeyCode::ControlLeft,
                    KeyCode::ControlRight,
                    KeyCode::SuperLeft,
                    KeyCode::SuperRight,
                ]))
                || input
                    .unit_order
                    .iter()
                    .any(|(i, a)| *i == Interaction::Pressed && *a == host::Order::Unit));
        let tech_quote = input
            .dispatch
            .iter()
            .any(|(i, a)| *i == Interaction::Pressed && a.action == RadialMenuAction::Dispatch);
        let direct = request.is_some()
            || input.keys.just_pressed(KeyCode::KeyJ)
            || input.inspect.iter().any(|i| *i == Interaction::Pressed);
        if pending.is_none() && !(direct || tech_quote || shortcut) {
            return;
        }
        if !scene.active
            || mode.flat
            || mode.photo.is_some()
            || input.setup.is_some()
            || (!direct && pending.is_none() && input.build.selected_tool != BuildTool::Select)
            || !input.modal.is_empty()
            || input.tutorial.current_step.is_some_and(|s| s.shows_modal())
        {
            return;
        }
        if pending.is_some()
            && (scene.site != desk.sites.active_site().map(|s| s.id)
                || !models.ready_for_handover())
        {
            return;
        }
        let id = pending.or(request.map(|r| r.0)).or(selected.0).or_else(|| {
            if direct {
                input.flow.next_job(&desk)
            } else {
                None
            }
        });
        let Some(id) = id else {
            if direct {
                patrol
                    .notify("Garage needs an installed charger with no other repair in progress.");
            }
            return;
        };
        let Ok((_, c, _)) = desk.units.get(id) else {
            return;
        };
        if direct
            && pending.is_none()
            && let Some(request) = c.connectors.callout
            && desk.request(request).is_some_and(|r| {
                r.status.is_open() && r.charger_entity == id && Some(r.site_id) == scene.site
            })
        {
            // Reopen the progress card, including after dismissing it or
            // visiting a different site. Never create another work order.
            input.flow.show_visit(id, request);
            selected.0 = None;
            if let Some(detail) = mode.detail.take() {
                mode.focus = Some(detail.prior);
            }
            mode.manage = false;
            mode.drawer = false;
            mode.follow.enabled = false;
            input.energy.open = false;
            input.pointer.just_pressed = false;
            return;
        }
        if !direct && pending.is_none() {
            if !eligible(c)
                || c.current_fault.is_none()
                || c.connectors.callout.is_some()
                || desk.tech.is_charger_queued(id)
            {
                return;
            }
            // A cable call belongs to this job. Consume its dispatch here
            // before the shared classic menu can start a second worker.
            if tech_quote {
                for (mut i, b) in &mut input.dispatch {
                    if b.action == RadialMenuAction::Dispatch && *i == Interaction::Pressed {
                        *i = Interaction::None;
                    }
                }
            }
            if shortcut {
                input.keys.clear_just_pressed(KeyCode::KeyH);
            }
        }
        let head = request.map_or_else(|| flow::head(c), |r| r.1);
        let Some(worker) = input.profile.character else {
            return;
        };
        let Some(grid) = c.grid_position else {
            return;
        };
        let tag = number(c);
        let rating = c.rated_power_kw;
        let leads = c.lead_set();
        let model = equipment::model_for(c);
        let cut = input.severed.contains(id)
            || c.current_fault == Some(kilowatt_tycoon::components::FaultType::CableTheft);
        let resuming = pending.is_some();
        let reservation = c.connectors.after_visit;
        let mut order = match if resuming {
            desk.resume()
        } else {
            desk.start(id, head, false)
        } {
            Ok(order) => order,
            Err(message) => {
                patrol.notify(message);
                return;
            }
        };
        if cable && !resuming {
            order.work.power.task = ServiceTask::Cable;
        }
        order.work.walking = None;
        let breakers: Vec<_> = order
            .breakers()
            .map(|(id, branch)| {
                let (_, charger, _) = desk.units.get(id).expect("installed breaker");
                (number(charger), branch)
            })
            .collect();
        let prior = SavedView {
            // A customer close-up or an energy overlay has its own
            // temporary framing. Return to the player's regular lot view.
            orbit: mode
                .detail
                .map(|d| d.prior)
                .or(mode.follow.restore)
                .or(mode.before_energy)
                .unwrap_or(**orbit),
            selected: selected.0,
            speed: desk.clock.running_speed(),
            paused: desk.clock.is_paused(),
        };
        commands.queue(|world: &mut World| {
            super::deck::cancel_tool(&mut world.resource_mut::<BuildState>());
        });
        input.energy.open = false;
        mode.manage = false;
        desk.clock.set_speed(GameSpeed::Service);
        mode.follow.enabled = false;
        mode.portrait = None;
        mode.drawer = false;
        mode.detail = None;
        mode.focus = None;
        mode.locations = false;
        mode.view_controls = false;
        selected.0 = None;
        let site = desk.sites.active_site().unwrap();
        let bay = equipment::mounting(&scene, site, grid);
        let electrical = order.electrical(site);
        let board = panel::Layout::new(site.archetype, order.work.board, &electrical);
        let mut floor = host::walk::Floor::new(&scene, site);
        let distribution = stage::panel_at(&scene, site, board, &mut floor);
        let worker_pose = input
            .hosts
            .single()
            .copied()
            .unwrap_or_else(|_| Transform::from_translation(host::entrance(&scene, site)));
        let ui_root = overlay::root(&mut commands);
        let root = commands
            .spawn((
                Transform::IDENTITY,
                Visibility::default(),
                Name::new("Garage work area"),
            ))
            .id();
        let estimate = if resuming {
            None
        } else {
            desk.estimate(&order, &input.profile)
        };
        let mut s = Session {
            delivery: delivery::Delivery {
                stock: site.parts_cart,
                parked: super::cart::Stop::current(&scene, site, &floor),
                dock: super::cart::Stop::bay(grid, bay),
                locker: super::cart::Stop::locker(&scene, site),
                run: None,
            },
            leads,
            before: order.work.clone(),
            order,
            model,
            rating,
            hold: None,
            estimate,
            affordable: estimate.is_some_and(|q| desk.can_cover(q)),
            practice: input.practice.is_some(),
            number: tag,
            breakers,
            board,
            electrical,
            worker,
            prior,
            bay,
            distribution,
            berth: stage::is_berth(site, grid),
            floor,
            root,
            ui_root,
            worker_pose,
            approach: None,
            exterior: None,
            path: default(),
            route_to: None,
            route_check: 0.,
            tech_available: desk.tech.is_available() && desk.tech.dispatch_queue.is_empty(),
            retry: input.saves.can_retry_service() && !input.weekly.active(),
            cut,
            route_length: 0.,
            distance_left: 0.,
            travel: host::walk::Travel::new(host::walk::Travel::REPAIR),
            readings: default(),
            briefing: true,
            quote_page: QuotePage::Service,
            guided: input.flow.guided,
            module_kw: [0.; 3],
            occupancy: desk.bay_status(id),
            reservation,
            can_defer: reservation.is_none()
                && input.build.is_open
                && !desk.clock.day_ending
                && input.practice.is_none(),
            site_revenue_at_entry: site.total_revenue,
            lot_extent: Orbit::lot_extent(&site.grid),
            before_overview: None,
            paused: false,
            leave_prompt: false,
            pack: PackMode::Repair,
            wide: false,
            detail: None,
            chosen: false,
            breaker_close: false,
            note: None,
            pitch: 0.,
            yaw: 0.,
            zoom: 1.,
            targets: default(),
            hot: None,
            drag: None,
            preview: None,
            tool: None,
            release: None,
            feedback: None,
            catch: None,
            restore_focus: input.window.focused,
            #[cfg(not(target_arch = "wasm32"))]
            test_roll: None,
        };
        let filter_practice = input
            .practice
            .as_ref()
            .is_some_and(|p| p.filter_handover(id));
        if resuming || filter_practice {
            s.briefing = false;
            s.chosen = true;
            s.worker_pose = s.bay.mul_transform(
                Transform::from_xyz(0.12, 0., 1.18)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            );
            let ground = s.floor.height(s.worker_pose.translation.xz());
            s.worker_pose.translation.y = ground;
            if s.work().tech {
                spawn_mechanic(&mut commands, &s);
            } else {
                *patrol = default();
                desk.hero.clear();
            }
            if filter_practice {
                practice::handover(&mut s, &mut desk, &mut commands);
            } else {
                s.note("Morning handover. Verify isolation again at the bay.");
            }
        }
        models.mount(&mut commands, &s);
        garage.active = Some(s);
        input.pointer.just_pressed = false;
        return;
    };
    let dt = input.clock.delta_secs();
    s.feedback = None;
    if let Some(site) = desk.sites.get_site(s.order.site) {
        s.delivery.stock = site.parts_cart;
    }
    desk.read_power(&mut s.order);
    if let Ok((_, c, _)) = desk.units.get(s.unit()) {
        s.module_kw = c.flow.slot_kw;
    }
    s.can_defer =
        s.reservation.is_none() && input.build.is_open && !desk.clock.day_ending && !s.practice;
    s.occupancy = desk.bay_status(s.unit());
    s.hold = (s.docked() && s.tool.is_none() && desk.can_suspend(&s.order)).then_some(
        if desk.clock.day_ending {
            "Resume in morning"
        } else {
            "Save job and leave"
        },
    );
    let inactive =
        background_page() || !input.window.focused && input.window.visible && s.restore_focus;
    if inactive && !s.work().complete() {
        s.paused = true;
        s.leave_prompt = false;
        s.release_pointer();
        s.restore_focus = false;
    } else if input.window.focused {
        s.restore_focus = true;
    }
    let recovering = s.work().recovery;
    let stale = desk.cancel_if_stale(&mut s.order);
    if !recovering && s.work().recovery {
        // A superseding ticket can arrive in the middle of a tool gesture.
        // Drop the gesture before routing the owner to the handback controls.
        s.frame();
        s.wide = false;
        s.hold = None;
    }
    if stale {
        patrol.notify("The work order changed. Check the station again.");
    }
    let pressed = (!stale && !inactive)
        .then(|| controls::read(s, &mut input))
        .flatten();
    let exit = stale
        || match pressed {
            Some(ButtonAction::Exit) if s.work().complete() && !s.fatal() => true,
            Some(ButtonAction::Exit)
                if s.briefing || s.work().can_cancel() && (s.paused || s.packing()) =>
            {
                desk.clock.set_speed(GameSpeed::Service);
                s.order.work.walking = None;
                s.order.work.remaining = 0.;
                desk.act(&mut s.order, Action::Cancel, &mut commands, rand::random)
                    .is_ok()
            }
            Some(ButtonAction::Retry | ButtonAction::Menu) if s.fatal() => {
                input
                    .save
                    .write(if s.retry && pressed == Some(ButtonAction::Retry) {
                        SaveAction::RetryService
                    } else {
                        SaveAction::Discard
                    });
                false
            }
            Some(ButtonAction::Hold) if s.paused && s.hold.is_some() => {
                match desk.suspend(&mut s.order) {
                    Ok(()) => {
                        if desk.clock.day_ending {
                            s.prior.paused = false;
                        }
                        true
                    }
                    Err(error) => {
                        s.note(error);
                        false
                    }
                }
            }
            Some(ButtonAction::Pause | ButtonAction::Leave) if !s.work().complete() => {
                s.paused = !s.paused;
                s.leave_prompt = s.paused && pressed == Some(ButtonAction::Leave);
                s.release_pointer();
                false
            }
            Some(ButtonAction::Pack) if s.paused || s.packing() => {
                s.set_pack(if s.packing() {
                    PackMode::Repair
                } else {
                    PackMode::Guided
                });
                false
            }
            Some(ButtonAction::PackAndLeave)
                if (s.paused || s.packing()) && s.work().exit_step().is_some() =>
            {
                s.set_pack(PackMode::Leaving);
                if !s.docked() && s.delivery.run.is_none() {
                    s.dispatch_cart(s.delivery.dock);
                }
                false
            }
            Some(ButtonAction::Resume) => {
                s.paused = false;
                s.leave_prompt = false;
                false
            }
            Some(
                a @ (ButtonAction::PartsAndCosts
                | ButtonAction::CustomizeCable
                | ButtonAction::BackToQuote),
            ) if s.cable_brief() => {
                s.quote_page = match a {
                    ButtonAction::CustomizeCable => QuotePage::Customize,
                    ButtonAction::BackToQuote if s.quote_page == QuotePage::Parts => {
                        QuotePage::Service
                    }
                    _ => QuotePage::Parts,
                };
                s.release_pointer();
                false
            }
            Some(ButtonAction::Guidance) if s.can_guide() => {
                s.guided = !s.guided;
                input.flow.guided = s.guided;
                s.hot = None;
                s.note = None;
                s.release_pointer();
                false
            }
            Some(ButtonAction::Overview) if !s.placing() => {
                s.before_overview = Some((s.detail, s.pitch, s.yaw, s.zoom, s.breaker_close));
                s.wide = true;
                s.note = None;
                s.frame();
                false
            }
            Some(ButtonAction::Return) => {
                s.frame();
                if s.wide
                    && let Some(view) = s.before_overview.take()
                {
                    (s.detail, s.pitch, s.yaw, s.zoom, s.breaker_close) = view;
                }
                s.wide = false;
                false
            }
            Some(ButtonAction::BreakerView) if s.can_inspect_breaker() => {
                let close = !s.breaker_close;
                s.frame();
                s.breaker_close = close;
                false
            }
            Some(ButtonAction::Inspect(part)) => {
                s.frame();
                s.detail = Some(part);
                false
            }
            Some(ButtonAction::AfterVisit) if s.briefing && !s.paused && s.can_defer => {
                match desk.after_visit(&mut s.order, &mut commands) {
                    Ok(()) => true,
                    Err(reason) => {
                        s.note(reason);
                        false
                    }
                }
            }
            Some(ButtonAction::SendAway(visitor)) if !s.paused && s.briefing => {
                match desk.send_away(&mut s.order, visitor, &mut commands) {
                    Ok(()) => {
                        s.occupancy = desk.bay_status(s.unit());
                        s.note("Driver sent away. Reputation −3.");
                    }
                    Err(error) => s.note(error),
                }
                false
            }
            Some(ButtonAction::Hire) if s.briefing && !s.paused && s.can_hire() => {
                match s
                    .estimate
                    .ok_or("Ask for a fresh estimate.")
                    .and_then(|price| desk.hire(&mut s.order, &input.profile, price))
                {
                    Ok(request) => {
                        input.flow.show_visit(s.unit(), request);
                        true
                    }
                    Err(reason) => {
                        s.note(reason);
                        false
                    }
                }
            }
            Some(ButtonAction::Hero)
                if s.briefing && !s.paused && s.occupancy == BayStatus::Free =>
            {
                *patrol = default();
                s.note = None;
                desk.hero.clear();
                s.order.work.walking = s.docked().then_some(Location::Bay);
                s.briefing = false;
                s.order.work.elapsed = 0.;
                s.frame();
                false
            }
            Some(ButtonAction::BringCart) if s.placing() && !s.paused => {
                s.dispatch_cart(s.delivery.dock);
                false
            }
            Some(ButtonAction::Restock) if s.can_restock() => {
                s.dispatch_cart(s.delivery.locker);
                false
            }
            Some(ButtonAction::Do(action))
                if !s.paused
                    && !s.placing()
                    && s.delivery.run.is_none()
                    && (!s.briefing
                        || matches!(
                            action,
                            Action::Upgrade
                                | Action::Finish(_)
                                | Action::Select(_)
                                | Action::Plan(_)
                        )) =>
            {
                if let Some(part) = s.missing(s.work(), action) {
                    s.note(s.shortage(part));
                    return;
                }
                if s.begin_precision(action) {
                    s.order.work.tick(dt);
                    return;
                }
                let before = s.order.work.clone();
                let sample = s.roll();
                match desk.act(&mut s.order, action, &mut commands, || sample) {
                    Ok(()) => {
                        if let Some(site) = desk.sites.get_site(s.order.site) {
                            s.delivery.stock = site.parts_cart;
                        }
                        s.finish_precision(action);
                        if let Some(p) = s.preview.take().filter(|p| p.last == Some(action)) {
                            s.order.work.remaining = s.order.work.remaining.min(p.remaining);
                        }
                        s.before = before;
                        s.note = None;
                        if action == Action::Refit
                            && s.work().head == s.work().quote.target
                            && !s.short_cable()
                        {
                            s.pack = PackMode::Guided;
                        }
                        if matches!(action, Action::SelectCircuit(_)) {
                            s.chosen = true;
                        }
                        if action == Action::Switch && !s.work().off {
                            s.chosen = false;
                        }
                        if !matches!(action, Action::Finish(_) | Action::Upgrade) {
                            // Stay at the selected device through the turn, lock and signature.
                            let close = s.breaker_close
                                && matches!(
                                    action,
                                    Action::SelectCircuit(_)
                                        | Action::Switch
                                        | Action::Lock
                                        | Action::Tag
                                );
                            s.wide = false;
                            s.frame();
                            s.breaker_close = close;
                        }
                        // Stowing the drawer returns to the cabinet. Keep
                        // the remaining cable work in sight.
                        if s.work().power.drawer.is_some() {
                            s.detail = Some(cabinet::Part::Rack);
                        } else if s.work().power.filter_out {
                            s.detail = Some(cabinet::Part::Fan);
                        }
                        if s.work().complete() {
                            if s.work().status == Status::HandedBack && !s.work().tech {
                                desk.hero.assign(s.order.site, s.unit());
                            }
                            desk.clock.pause();
                        }
                    }
                    Err(error) => {
                        // A changed site must never turn a declined action into a retry loop.
                        if s.leaving() {
                            s.set_pack(PackMode::Guided);
                        }
                        s.tool = None;
                        s.preview = None;
                        if action == Action::Remove {
                            s.catch = Some((s.work().head, 0.));
                        }
                        s.note(error);
                    }
                }
                false
            }
            _ => false,
        };
    if exit {
        commands.entity(s.root).try_despawn();
        commands.entity(s.ui_root).try_despawn();
        desk.clock.set_speed(s.prior.speed);
        if s.prior.paused {
            desk.clock.pause();
        }
        // Keep a cancelled inspection in context. Returning from a repair
        // or booking a later visit puts the station back in charge of the UI.
        let done = s.work().status == Status::HandedBack && !s.practice;
        // Viewing a quote isn't a dispatch. Back keeps the opening until
        // the player explicitly releases it on the lot.
        let keep = s.briefing
            && !stale
            && !desk.clock.day_ending
            && s.reservation.is_some()
            && pressed == Some(ButtonAction::Exit);
        if keep && let Ok((_, mut c, _)) = desk.units.get_mut(s.unit()) {
            c.connectors.after_visit = s.reservation;
        }
        let deferred = keep
            || matches!(pressed, Some(ButtonAction::AfterVisit | ButtonAction::Hire)) && !stale;
        if done {
            let power = s.work().power;
            input
                .flow
                .handback(s.unit(), &desk, power.filter_cleaned.then_some(power));
        }
        selected.0 = if done || deferred {
            None
        } else {
            s.prior.selected
        };
        if done || deferred {
            // Pull back along the same arc as the station camera. The
            // player can interrupt the move by panning or following a car.
            mode.focus = Some(s.prior.orbit);
        } else {
            **orbit = s.prior.orbit;
        }
        input.pointer.just_pressed = false;
        garage.active = None;
        return;
    }
    // A click approves the estimate visible on the preceding frame.
    // Refresh after reading input so a changed trip cannot silently cost more.
    if s.briefing {
        s.estimate = desk.estimate(&s.order, &input.profile);
        s.affordable = s.estimate.is_some_and(|q| desk.can_cover(q));
        s.tech_available = desk.tech.is_available() && desk.tech.dispatch_queue.is_empty();
    }
    if s.paused || s.work().complete() {
        desk.clock.pause();
    } else {
        desk.clock.set_speed(GameSpeed::Service);
        if let Some((_, timer)) = &mut s.note {
            *timer -= dt;
            if *timer <= 0. {
                s.note = None;
            }
        }
        if let Some((i, t)) = s.catch {
            s.catch = (t < 0.34).then_some((i, t + dt));
        }
        if !s.briefing {
            s.order.work.tick(dt);
            if s.breaker_close && !s.chosen && !s.work().off && s.work().remaining <= 0. {
                s.frame();
            }
            if s.delivery.run.is_some() {
                s.move_cart(dt, &input, &mut desk);
            } else {
                s.walk(dt, &input, &desk.drivers.as_readonly());
            }
        }
    }
}
