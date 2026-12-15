//! A live work area on the selected pad. The shared simulation still owns
//! power, visits, incidents, billing, and the time of day.
use super::{Orbit, Scene, ViewMode, charger::garage as cabinet, equipment, host};
use bevy::{
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    ui::UiSystems,
};
use kilowatt_tycoon::{
    components::{Charger, Driver},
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

mod panel;
mod stage;
pub(super) use stage::Mechanic;
mod choices;
mod controls;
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
    pub request: Option<(Entity, usize)>,
    pub(super) active: Option<Session>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Component)]
pub(super) enum ButtonAction {
    Do(Action),
    Dispatch(bool),
    SendAway(Entity),
    Guidance,
    Pause,
    Overview,
    Inspect(cabinet::Part),
    Return,
    Retry,
    Menu,
    Exit,
    Resume,
    Hold,
    Pack,
    Apply,
    Shift(i8),
    PutDown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Point {
    Equipment(cabinet::Part),
    Directory(panel::Part),
    Barricade,
    Cabinet,
    Panel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    point: Point,
    action: ButtonAction,
    pos: Vec2,
    radius: f32,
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

pub(super) struct Session {
    order: Order,
    model: usize,
    rating: f32,
    hold: Option<&'static str>,
    tech_first: bool,
    practice: bool,
    number: usize,
    other: Option<usize>,
    adjacent_load: f32,
    cut: bool,
    route_length: f32,
    distance_left: f32,
    worker: CharacterKind,
    tech_available: bool,
    retry: bool,
    pub(super) briefing: bool,
    pub(super) guided: bool,
    pub(super) module_kw: [f32; 3],
    pub(super) occupancy: BayStatus,
    paused: bool,
    packing: bool,
    wide: bool,
    detail: Option<cabinet::Part>,
    chosen: bool,
    note: Option<(&'static str, f32)>,
    prior: SavedView,
    root: Entity,
    bay: Transform,
    distribution: Transform,
    pub(super) worker_pose: Transform,
    path: Vec<Vec2>,
    route_to: Option<Location>,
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
        self.targets
            .iter()
            .find(|t| t.action == button)
            .map(|t| t.pos)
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
            && !self.packing
            && !w.verified
            && !w.skipped_check()
            && w.status == Status::Working
            && w.remaining <= 0.
            && !self.travelling()
            && w.test == Test::Pending
    }
    fn frame(&mut self) {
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
    pub(super) fn walking_pose(&self) -> Option<Transform> {
        (!self.briefing && !self.work().tech).then_some(self.worker_pose)
    }
    pub(super) fn show_worker(&self) -> bool {
        !self.briefing && !self.fatal() && (self.travelling() || self.wide || self.locating())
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
    practice::install(app);
    shift::install(app);
    cabinet::install(app);
    panel::install(app);
    app.init_resource::<Garage>()
        .init_resource::<MorningWork>()
        .add_systems(
            Update,
            control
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
            (stage::project, hands::perform)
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
                overlay::paint,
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
    Without<Open>,
    Without<host::Order>,
    Without<ButtonAction>,
);

#[derive(SystemParam)]
pub(super) struct Input<'w, 's> {
    practice: Option<Res<'w, practice::Practice>>,
    keys: ResMut<'w, ButtonInput<KeyCode>>,
    pointer: ResMut<'w, GamePointer>,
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

fn number(charger: &Charger) -> usize {
    charger
        .id
        .strip_prefix("chg_")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
        .max(1)
}

/// Without a selection, offer the most urgent job at the current site.
/// A briefing never spends money or sends anyone away.
fn next_job(desk: &Desk) -> Option<Entity> {
    let site = desk.sites.viewed_site_id?;
    desk.units
        .iter()
        .filter(|(id, c, owner)| {
            owner.site_id == site
                && eligible(c)
                && c.grid_position.is_some()
                && !c.connectors.interrupted
                && !c.connectors.service
                && !desk.tech.is_charger_queued(*id)
        })
        .min_by_key(|(id, c, _)| {
            let spec = c.rack_spec();
            let priority = if c.current_fault.is_some() {
                0
            } else if c.rack_offline() {
                1
            } else if c.rack.degraded(spec.count) {
                2
            } else if c.connectors.heads[c.service_head()].wear()
                >= kilowatt_tycoon::components::LeadWear::URGENT
            {
                3
            } else {
                4
            };
            (
                priority,
                desk.bay_status(*id) != BayStatus::Free,
                spec.count == 0,
                number(c),
            )
        })
        .map(|(id, _, _)| id)
}

fn background_page() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window().is_some_and(|w| {
            w.document().is_some_and(|doc| {
                doc.hidden()
                    || (doc.get_element_by_id("splash-page").is_some()
                        && w.location().hash().is_ok_and(|h| h != "#play"))
            })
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
        let request = garage.request.take();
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
        let tech_first = input
            .dispatch
            .iter()
            .any(|(i, a)| *i == Interaction::Pressed && a.action == RadialMenuAction::Dispatch);
        let direct = request.is_some()
            || input.keys.just_pressed(KeyCode::KeyJ)
            || input.inspect.iter().any(|i| *i == Interaction::Pressed);
        if pending.is_none() && !(direct || tech_first || shortcut) {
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
        let id = pending
            .or(request.map(|r| r.0))
            .or(selected.0)
            .or_else(|| if direct { next_job(&desk) } else { None });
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
        if !direct && pending.is_none() {
            if !eligible(c) || c.current_fault.is_none() || desk.tech.is_charger_queued(id) {
                return;
            }
            // A cable call belongs to this job. Consume its dispatch here
            // before the shared classic menu can start a second worker.
            if tech_first {
                for (mut i, b) in &mut input.dispatch {
                    if b.action == RadialMenuAction::Dispatch && *i == Interaction::Pressed {
                        *i = Interaction::None;
                    }
                }
                if !desk.tech.is_available() {
                    patrol.notify("Technician busy. Open Garage to work as your hero.");
                    return;
                }
            }
            if shortcut {
                input.keys.clear_just_pressed(KeyCode::KeyH);
            }
        }
        let head = request.map_or_else(|| c.service_head(), |r| r.1);
        let Some(worker) = input.profile.character else {
            return;
        };
        let Some(grid) = c.grid_position else {
            return;
        };
        let tag = number(c);
        let rating = c.rated_power_kw;
        let model = equipment::model_for(c);
        let cut = input.severed.contains(id)
            || c.current_fault == Some(kilowatt_tycoon::components::FaultType::CableTheft);
        let resuming = pending.is_some();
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
        order.work.walking = None;
        let other = order
            .adjacent
            .and_then(|e| desk.units.get(e).ok())
            .map(|(_, c, _)| number(c));
        let prior = SavedView {
            orbit: **orbit,
            selected: selected.0,
            speed: desk.clock.running_speed(),
            paused: desk.clock.is_paused(),
        };
        commands.queue(|world: &mut World| {
            super::deck::cancel_tool(&mut world.resource_mut::<BuildState>());
        });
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
        let floor = host::walk::Floor::new(&scene, site);
        let distribution = stage::panel_at(&scene, site, grid, bay, &floor);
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
        let mut s = Session {
            before: order.work.clone(),
            order,
            model,
            rating,
            hold: None,
            tech_first,
            practice: input.practice.is_some(),
            number: tag,
            other,
            worker,
            prior,
            bay,
            distribution,
            floor,
            root,
            ui_root,
            worker_pose,
            path: default(),
            route_to: None,
            tech_available: desk.tech.is_available(),
            retry: input.saves.can_retry_service() && !input.weekly.active(),
            cut,
            route_length: 0.,
            distance_left: 0.,
            adjacent_load: 0.,
            briefing: true,
            guided: false,
            module_kw: [0.; 3],
            occupancy: desk.bay_status(id),
            paused: false,
            packing: false,
            wide: false,
            detail: None,
            chosen: false,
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
        if resuming {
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
            s.note("Morning handover. The work area is still secured.");
        }
        models.mount(&mut commands, &s);
        garage.active = Some(s);
        input.pointer.just_pressed = false;
        return;
    };
    let dt = input.clock.delta_secs();
    s.tech_available = desk.tech.is_available();
    s.feedback = None;
    desk.read_power(&mut s.order);
    if let Ok((_, c, _)) = desk.units.get(s.unit()) {
        s.module_kw = c.flow.slot_kw;
    }
    s.occupancy = desk.bay_status(s.unit());
    s.hold = (s.tool.is_none() && desk.can_suspend(&s.order)).then_some(if desk.clock.day_ending {
        "Resume in morning"
    } else {
        "Save job and leave"
    });
    s.adjacent_load = s
        .order
        .adjacent
        .and_then(|e| desk.units.get(e).ok())
        .map_or(0., |(_, c, _)| c.current_power_kw);
    let inactive =
        background_page() || !input.window.focused && input.window.visible && s.restore_focus;
    if inactive && !s.work().complete() {
        s.paused = true;
        s.release_pointer();
        s.restore_focus = false;
    } else if input.window.focused {
        s.restore_focus = true;
    }
    let stale = desk.cancel_if_stale(&mut s.order);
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
                if s.briefing || s.work().can_cancel() && (s.paused || s.packing) =>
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
            Some(ButtonAction::Pause) if !s.work().complete() => {
                s.paused = !s.paused;
                s.release_pointer();
                false
            }
            Some(ButtonAction::Pack) if s.paused => {
                s.packing = !s.packing;
                s.paused = false;
                s.note = None;
                s.wide = false;
                s.frame();
                false
            }
            Some(ButtonAction::Resume) => {
                s.paused = false;
                false
            }
            Some(ButtonAction::Guidance) if s.can_guide() => {
                s.guided = !s.guided;
                s.hot = None;
                s.note = None;
                s.release_pointer();
                false
            }
            Some(ButtonAction::Overview) => {
                s.wide = !s.wide;
                s.frame();
                false
            }
            Some(ButtonAction::Return) => {
                s.wide = false;
                s.frame();
                false
            }
            Some(ButtonAction::Inspect(part)) => {
                s.frame();
                s.detail = Some(part);
                false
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
            Some(ButtonAction::Dispatch(tech))
                if s.briefing && s.occupancy == BayStatus::Free && (!tech || s.tech_available) =>
            {
                if tech {
                    desk.tech.manual = Some(s.unit());
                    desk.game.record_dispatch();
                    s.order.work.tech = true;
                    s.worker_pose = Transform::from_translation(host::entrance(
                        &scene,
                        desk.sites.active_site().unwrap(),
                    ));
                    spawn_mechanic(&mut commands, s);
                } else {
                    *patrol = default();
                }
                s.note = None;
                if s.practice {
                    s.worker_pose = shift::approach(s.bay);
                }
                if !tech || desk.hero.guards(s.order.site, s.unit()) {
                    desk.hero.clear();
                }
                s.order.work.walking = Some(Location::Bay);
                s.briefing = false;
                s.order.work.elapsed = 0.;
                s.frame();
                false
            }
            Some(ButtonAction::Do(action))
                if !s.paused
                    && (!s.briefing
                        || matches!(
                            action,
                            Action::Upgrade
                                | Action::Finish(_)
                                | Action::Select(_)
                                | Action::PowerJob
                        )) =>
            {
                if s.begin_precision(action) {
                    s.order.work.tick(dt);
                    return;
                }
                let before = s.order.work.clone();
                let sample = s.roll();
                match desk.act(&mut s.order, action, &mut commands, || sample) {
                    Ok(()) => {
                        s.finish_precision(action);
                        if let Some(p) = s.preview.take().filter(|p| p.last == Some(action)) {
                            s.order.work.remaining = s.order.work.remaining.min(p.remaining);
                        }
                        s.before = before;
                        s.note = None;
                        if action == Action::Refit && s.work().head == s.work().quote.target {
                            s.packing = true;
                        }
                        if matches!(action, Action::SelectCircuit(_)) {
                            s.chosen = true;
                        }
                        if action == Action::Switch && !s.work().off {
                            s.chosen = false;
                        }
                        if !matches!(action, Action::Finish(_) | Action::Upgrade) {
                            s.wide = false;
                            s.frame();
                        }
                        // Stowing the drawer returns to the cabinet. Keep
                        // the remaining cable work in sight.
                        if s.work().power.drawer.is_some() {
                            s.detail = Some(cabinet::Part::Rack);
                        }
                        if s.work().complete() {
                            if s.work().status == Status::HandedBack && !s.work().tech {
                                desk.hero.assign(s.order.site, s.unit());
                            }
                            desk.clock.pause();
                        }
                    }
                    Err(error) => {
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
        selected.0 = s.prior.selected;
        **orbit = s.prior.orbit;
        input.pointer.just_pressed = false;
        garage.active = None;
        return;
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
            s.walk(dt, &input, &desk.drivers.as_readonly());
        }
    }
}
