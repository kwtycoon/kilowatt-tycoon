//! A paused inspection of one installed lead. The moving sample uses the
//! same plug, latch and vehicle inlet as live sessions. Only an explicit
//! handoff to the live garage can replace parts on a station.
pub(super) mod maintenance;
pub(super) mod panel;
mod pinout;
mod preview;
mod springs;
pub(super) mod studio;

use super::{Scene, ViewMode, charger, equipment, traffic::access};
use bevy::{
    ecs::system::SystemParam,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    render::render_resource::TextureFormat,
    ui::{RelativeCursorPosition, UiSystems},
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, ConnectorOperation, Driver, LeadSet, LeadWear},
    helpers::GamePointer,
    resources::{
        BuildState, BuildTool, GameClock, GameSpeed, GameState, MultiSiteManager,
        SelectedChargerEntity, TechnicianState, TutorialState,
    },
    states::{self, AppState, SetupStep},
    systems::{BlockingModal, ConnectorInspection, GameSystemSet, connector_quote},
};

#[derive(Component)]
pub(super) struct Open(pub usize);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Plug,
    Inlet,
    Pinout,
    Fit,
    Section,
}

impl View {
    fn animated(self) -> bool {
        matches!(self, View::Fit | View::Section)
    }
}

pub(super) use kilowatt_tycoon::components::ConnectorStandard as Family;

fn family_for_model(model: usize) -> Family {
    match model {
        1 => Family::J1772,
        charger::MCS => Family::Mcs,
        _ => Family::Ccs1,
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Back,
    Head(usize),
    Inlet(Family),
    View(View),
    Pin(usize),
    Reset,
    Playback,
    Preview,
    Replace,
    Cancel,
}

#[derive(Component)]
pub(super) struct Workshop {
    pub unit: Entity,
    pub head: usize,
    pub view: View,
    pub inlet: Family,
    pub pin: Option<usize>,
    pub confirming: bool,
    follows_driver: bool,
    preview: Option<preview::Preview>,
    prior: GameSpeed,
    model: usize,
    installed: Option<LeadSet>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pub clock: f32,
    pub playing: bool,
    drag: Option<(Vec2, Vec2)>,
    dragging_time: bool,
    hot: Option<usize>,
    eye: Transform,
    image: Handle<Image>,
}

impl Workshop {
    fn cable(&self) -> Family {
        self.installed.map_or_else(
            || family_for_model(self.model),
            |leads| leads.standard(self.head),
        )
    }

    fn plug_model(&self) -> usize {
        charger::plug_model(self.model, self.cable())
    }

    fn inlets(&self) -> &'static [Family] {
        match self.cable() {
            Family::J1772 => &[Family::J1772, Family::Ccs1],
            Family::Ccs1 => &[Family::Ccs1],
            Family::Mcs => &[Family::Mcs],
            Family::Nacs => &[Family::Nacs],
        }
    }

    fn select_inlet(&mut self, inlet: Family) {
        if !self.inlets().contains(&inlet) {
            return;
        }
        self.inlet = inlet;
        self.hot = None;
        match self.view {
            // Make the change visible when only the handle or a single
            // identical contact would otherwise be in view.
            View::Plug | View::Section => self.reset_view(View::Pinout, self.pin),
            View::Inlet | View::Pinout if self.pin.is_some_and(|i| i >= inlet.positions()) => {
                self.reset_view(self.view, None);
            }
            _ => {}
        }
        // The callouts use the new projection from the first frame.
        self.eye = studio::lens(self);
    }

    pub(in crate::live) fn lead(&self, c: &Charger) -> LeadWear {
        self.preview
            .as_ref()
            .map_or(c.connectors.heads[self.head], preview::Preview::current)
    }

    pub(in crate::live) fn testing(&self) -> bool {
        self.preview.is_some()
    }

    /// In a J1772-on-combo cutaway there is no cable part opposite a DC
    /// pin. Keep the pin visible without a fictitious moving socket.
    fn bare_pin(&self) -> bool {
        self.view == View::Section && self.pin.is_some_and(|i| i >= self.cable().positions())
    }

    pub(in crate::live) fn has_motion(&self) -> bool {
        self.view.animated() && !self.bare_pin()
    }

    pub(super) fn mechanism(&self) -> (bool, bool, bool) {
        let (pressed, seated) = studio::signals(self.clock);
        (pressed, seated, self.model == 1)
    }

    fn new(
        unit: Entity,
        head: usize,
        model: usize,
        prior: GameSpeed,
        image: Handle<Image>,
    ) -> Self {
        let mut inspect = Self {
            unit,
            head,
            model,
            installed: None,
            prior,
            image,
            view: View::Plug,
            inlet: family_for_model(model),
            pin: None,
            confirming: false,
            follows_driver: false,
            preview: None,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            clock: 0.,
            playing: true,
            drag: None,
            dragging_time: false,
            hot: None,
            eye: default(),
        };
        inspect.reset_view(View::Plug, None);
        inspect.eye = studio::lens(&inspect);
        inspect
    }

    fn reset_view(&mut self, view: View, pin: Option<usize>) {
        let cut = view != self.view;
        let preserve = cut && self.view.animated() && view.animated() && !self.playing;
        let pin = if view == View::Section {
            Some(
                pin.filter(|&i| i < self.inlet.positions())
                    .unwrap_or(self.cable().power_pair() + 1),
            )
        } else if view == View::Fit {
            None
        } else {
            pin.filter(|&i| i < self.pin_count(view))
        };
        self.view = view;
        self.pin = pin;
        self.zoom = 1.;
        if !preserve {
            self.clock = 0.;
            self.playing = true;
        }
        self.drag = None;
        self.dragging_time = false;
        self.hot = None;
        (self.yaw, self.pitch) = match (view, pin) {
            (View::Pinout, _) => (0., 0.),
            (View::Section, _) => (-0.30, 0.20),
            (View::Fit, _) => (-0.265, 0.19),
            (View::Plug, Some(_)) => (-0.218, 0.124),
            (View::Inlet, Some(i)) => {
                // Look across the exposed shank, away from the nearest
                // recess wall. The shoulder and insulating tip stay legible.
                let (x, y, _) = charger::PINS[i];
                let side = if x > 0. { -1. } else { 1. };
                (side * 0.443, if y < 0. { 0.19 } else { -0.15 })
            }
            (View::Plug, _) => (-0.31, 0.15),
            _ => (0.18, 0.135),
        };
        if cut {
            self.eye = studio::lens(self);
        }
    }

    fn select_pin(&mut self, index: usize) {
        if index >= self.pin_count(self.view) {
            return;
        }
        match self.view {
            View::Section => {
                // Compare contacts at the same insertion depth, including
                // when the fit test has been paused or scrubbed.
                self.pin = Some(index);
            }
            View::Fit => self.reset_view(View::Section, Some(index)),
            _ => self.reset_view(self.view, (self.pin != Some(index)).then_some(index)),
        }
    }

    fn pin_count(&self, end: View) -> usize {
        if end == View::Plug {
            self.cable().positions()
        } else {
            self.inlet.positions()
        }
    }

    fn update_lens(&mut self, dt: f32) {
        let target = studio::lens(self);
        if self.view.animated() || self.drag.is_some() {
            self.eye = target;
            return;
        }
        let t = 1. - (-dt * 17.).exp();
        self.eye.translation = self.eye.translation.lerp(target.translation, t);
        self.eye.rotation = self.eye.rotation.slerp(target.rotation, t);
    }
}

#[derive(SystemParam)]
pub(super) struct Service<'w, 's> {
    tech: Res<'w, TechnicianState>,
    visits: Res<'w, super::handling::Handling>,
    handling: Query<'w, 's, (&'static ConnectorOperation, Option<&'static Driver>)>,
}

impl Service<'_, '_> {
    fn inlet_for(&self, unit: Entity, cable: Family) -> Family {
        if cable == Family::J1772
            && self.handling.iter().any(|(op, driver)| {
                op.charger == unit && driver.is_some_and(|d| access::combo_inlet(d.vehicle_type))
            })
        {
            Family::Ccs1
        } else {
            cable
        }
    }

    fn needs_garage(&self, unit: Entity, charger: &Charger) -> bool {
        kilowatt_tycoon::systems::garage::eligible(charger)
            && !self.tech.blocks_charger(unit)
            && !self.tech.is_charger_queued(unit)
            && (charger.is_charging
                || charger.current_fault.is_some()
                || charger.connectors.engaged.is_some()
                || self.handling.iter().any(|(o, _)| o.charger == unit))
    }

    fn busy(&self, unit: Entity) -> bool {
        self.tech.blocks_charger(unit)
            || self.tech.is_charger_queued(unit)
            || self.handling.iter().any(|(o, _)| o.charger == unit)
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        control
            .before(GameSystemSet::TimeUpdate)
            .before(GameSystemSet::BuildInput)
            .before(super::photo::toggle)
            .before(super::management::escape)
            .before(states::toggle_pause),
    )
    .add_systems(
        PostUpdate,
        (
            panel::refresh.before(UiSystems::Prepare),
            (maintenance::mount, maintenance::refresh)
                .chain()
                .after(super::deck::layout)
                .before(UiSystems::Prepare),
            (studio::sync, studio::sections, studio::pose)
                .chain()
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate),
        ),
    );
}

#[derive(SystemParam)]
pub(super) struct Input<'w, 's> {
    keys: ResMut<'w, ButtonInput<KeyCode>>,
    buttons: ResMut<'w, ButtonInput<MouseButton>>,
    pointer: ResMut<'w, GamePointer>,
    wheel: Res<'w, AccumulatedMouseScroll>,
    motion: Res<'w, AccumulatedMouseMotion>,
    from_list: Query<
        'w,
        's,
        (&'static maintenance::InspectLead, &'static Interaction),
        Changed<Interaction>,
    >,
    open: Query<'w, 's, (&'static Open, &'static Interaction), Changed<Interaction>>,
    clicks: Query<'w, 's, (&'static Action, &'static Interaction), Changed<Interaction>>,
    timeline: Query<'w, 's, &'static RelativeCursorPosition, With<panel::Scrubber>>,
    cycles: Query<'w, 's, &'static RelativeCursorPosition, With<panel::Cycles>>,
    hover: Query<'w, 's, (&'static Action, &'static Interaction)>,
    target: Query<
        'w,
        's,
        (&'static RelativeCursorPosition, &'static ComputedNode),
        With<panel::Viewport>,
    >,
}

impl Input<'_, '_> {
    fn orbit(&self, view: &mut Workshop) {
        let Ok((cursor, node)) = self.target.single() else {
            return;
        };
        view.hot = self.hover.iter().find_map(|(a, i)| match (*a, *i) {
            (Action::Pin(index), Interaction::Hovered) => Some(index),
            _ => None,
        });
        let down = self.pointer.just_pressed || self.buttons.just_pressed(MouseButton::Left);
        let held = self.pointer.pressed || self.buttons.pressed(MouseButton::Left);
        if let Some(test) = view.preview.as_mut()
            && let Ok(t) = self.cycles.single()
        {
            test.dragging |= down && t.cursor_over();
            if test.dragging {
                if let Some(pt) = t.normalized {
                    test.seek(pt.x + 0.5);
                }
                test.dragging = held;
                return;
            }
        }
        if view.view == View::Pinout {
            if cursor.cursor_over() {
                view.hot = cursor.normalized.and_then(|p| pinout::pick(view, p));
                if down && let Some(i) = view.hot {
                    view.select_pin(i);
                }
            }
            return;
        }
        if view.has_motion()
            && let Ok(t) = self.timeline.single()
        {
            if down && t.cursor_over() {
                view.dragging_time = true;
            }
            if view.dragging_time {
                if let Some(pt) = t.normalized {
                    view.clock = (pt.x + 0.5).clamp(0., 1.) * studio::PERIOD;
                    view.playing = false;
                }
                view.dragging_time = held;
                return;
            }
        }
        let point = cursor.normalized;
        if cursor.cursor_over() {
            if self.buttons.just_pressed(MouseButton::Right) {
                view.reset_view(view.view, None);
            }
            if down {
                view.drag = point.map(|p| (p, p));
            }
            if view.drag.is_none() && !view.view.animated() {
                view.hot = point.and_then(|p| studio::pick(view, p));
            }
            let k = if self.wheel.unit == MouseScrollUnit::Line {
                0.16
            } else {
                0.004
            };
            let limit = if view.pin.is_some() { 2.4 } else { 3.6 };
            view.zoom = (view.zoom * (self.wheel.delta.y * k).exp()).clamp(0.45, limit);
        }
        if let Some((start, last)) = view.drag {
            if held {
                let mut delta = if down { Vec2::ZERO } else { self.motion.delta };
                if self.pointer.is_touch
                    && let Some(pt) = point
                {
                    delta = (pt - last) * node.size() * node.inverse_scale_factor();
                    view.drag = Some((start, pt));
                }
                view.yaw -= delta.x * 0.009;
                view.pitch = (view.pitch + delta.y * 0.009).clamp(-1.42, 1.42);
            } else {
                view.drag = None;
                if let Some(pt) = point
                    && (pt - start).length() < 0.011
                    && cursor.cursor_over()
                    && let Some(pin) = studio::pick(view, pt)
                {
                    view.select_pin(pin);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn control(
    mut commands: Commands,
    (scene, mode, sites): (Res<Scene>, Res<ViewMode>, Res<MultiSiteManager>),
    (state, build): (Res<State<AppState>>, Res<BuildState>),
    (setup, tutorial): (Option<Res<SetupStep>>, Res<TutorialState>),
    mut selection: ResMut<SelectedChargerEntity>,
    other: Query<(), (BlockingModal, Without<ConnectorInspection>)>,
    mut input: Input,
    mut clock: ResMut<GameClock>,
    (game, mut garage): (Res<GameState>, ResMut<super::garage::Garage>),
    service: Service,
    chargers: Query<(&Charger, &BelongsToSite)>,
    mut active: Query<(Entity, &mut Workshop)>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    time: Res<Time<Real>>,
) {
    let row = input
        .from_list
        .iter()
        .find_map(|(target, i)| (*i == Interaction::Pressed).then_some(*target));
    let shortcut = input.keys.just_pressed(KeyCode::KeyI);
    let clicked = input
        .open
        .iter()
        .find_map(|(open, i)| (*i == Interaction::Pressed).then_some(open.0));
    let toggle = row.is_some() || shortcut || clicked.is_some();
    if !toggle && active.is_empty() {
        return;
    }
    // During a visit I opens the exact lead in the driver's hand. Don't
    // change the site selection or lose the follow shot when closing it.
    // Cycling with N can leave a different cabinet selected. The shortcut
    // follows the customer, while a click always opens what was clicked.
    let via_follow = active.single().map_or(shortcut, |(_, w)| w.follows_driver);
    let followed = mode
        .follow
        .target
        .filter(|_| mode.follow.enabled && row.is_none() && via_follow)
        .and_then(|driver| service.visits.lead(driver));
    let selected = row
        .map(|r| r.unit)
        .or(followed.map(|(unit, _)| unit))
        .or(selection.0)
        .filter(|&e| {
            scene.active
                && !mode.flat
                && mode.photo.is_none()
                && build.selected_tool == BuildTool::Select
                && state.get() == &AppState::Playing
                && setup.is_none()
                && tutorial.current_step.is_none_or(|s| !s.shows_modal())
                && other.is_empty()
                && chargers
                    .get(e)
                    .is_ok_and(|(_, b)| Some(b.site_id) == sites.viewed_site_id)
        });
    if let Ok((id, mut w)) = active.single_mut() {
        let action = input
            .clicks
            .iter()
            .find_map(|(a, i)| (*i == Interaction::Pressed).then_some(*a));
        let escape = input.keys.just_pressed(KeyCode::Escape);
        let exit = toggle
            || (escape && !w.confirming && !w.testing())
            || action == Some(Action::Back)
            || selected != Some(w.unit)
            || chargers.get(w.unit).is_ok_and(|(c, _)| {
                w.installed != Some(c.lead_set()) || w.model != equipment::model_for(c)
            });
        if exit {
            commands.entity(id).despawn();
            if !mode.connected && clock.is_paused() {
                clock.set_speed(w.prior);
            }
        } else {
            if !mode.connected {
                clock.pause();
            }
            let (charger, _) = chargers.get(w.unit).unwrap();
            if escape || action == Some(Action::Cancel) {
                w.confirming = false;
                w.preview = None;
            } else if let Some(action) = action {
                if action != Action::Replace {
                    w.confirming = false;
                }
                match action {
                    Action::Head(i) if i < charger.lead_count() => {
                        w.preview = None;
                        let family = charger.lead_set().standard(i);
                        if family != w.cable() {
                            // The bench caches its head meshes and pin labels per target.
                            let image = images.add(Image::new_target_texture(
                                panel::WIDTH * 2,
                                panel::HEIGHT * 2,
                                TextureFormat::Rgba8UnormSrgb,
                                None,
                            ));
                            let mut next = Workshop::new(w.unit, i, w.model, w.prior, image);
                            next.installed = Some(charger.lead_set());
                            next.inlet = service.inlet_for(w.unit, family);
                            next.follows_driver = w.follows_driver;
                            next.reset_view(w.view, None);
                            next.eye = studio::lens(&next);
                            commands.entity(id).despawn();
                            panel::mount(&mut commands, &assets, charger, next, mode.connected);
                            return;
                        }
                        w.head = i;
                    }
                    Action::Pin(i) => w.select_pin(i),
                    Action::Inlet(inlet) => w.select_inlet(inlet),
                    Action::View(view) => {
                        let pin = w.pin.filter(|_| view != View::Fit);
                        w.reset_view(view, pin);
                    }
                    Action::Playback => w.playing = !w.playing,
                    Action::Preview => {
                        if w.preview.take().is_none()
                            && let Some(site) = sites.active_site()
                        {
                            w.preview = Some(preview::Preview::new(
                                charger,
                                w.head,
                                site.service_strategy.maintenance_investment,
                            ));
                        }
                        w.drag = None;
                    }
                    Action::Replace if !mode.connected && !w.testing() => {
                        let busy = service.busy(w.unit);
                        let available = connector_quote(charger, w.head, busy, &game).is_ok();
                        if service.needs_garage(w.unit, charger) || w.confirming && available {
                            garage.open_cable(w.unit, w.head);
                            commands.entity(id).despawn();
                            clock.set_speed(w.prior);
                        } else {
                            w.confirming = available;
                        }
                    }
                    Action::Reset => {
                        let view = w.view;
                        w.reset_view(view, None);
                    }
                    _ => {}
                }
            }
            input.orbit(&mut w);
            if w.has_motion() && w.playing {
                w.clock = (w.clock + time.delta_secs().min(0.1)) % studio::PERIOD;
            }
            w.update_lens(time.delta_secs());
        }
    } else if let Some(unit) = selected {
        let (c, _) = chargers.get(unit).unwrap();
        let image = images.add(Image::new_target_texture(
            panel::WIDTH * 2,
            panel::HEIGHT * 2,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
        let head = row
            .map(|r| r.head)
            .or(clicked)
            .or(followed.map(|(_, i)| i))
            .filter(|&i| i < c.lead_count())
            .unwrap_or_else(|| super::inspect::lead(c));
        let mut inspect = Workshop::new(unit, head, equipment::model_for(c), clock.speed, image);
        inspect.installed = Some(c.lead_set());
        inspect.inlet = service.inlet_for(unit, inspect.cable());
        inspect.eye = studio::lens(&inspect);
        inspect.follows_driver = followed.is_some();
        if followed.is_none() && selection.0 != Some(unit) {
            selection.0 = Some(unit);
        }
        if !mode.connected {
            clock.pause();
        }
        panel::mount(&mut commands, &assets, c, inspect, mode.connected);
    } else {
        return;
    }
    *input.pointer = GamePointer::default();
    input.keys.clear_just_pressed(KeyCode::Escape);
    input.keys.clear_just_pressed(KeyCode::KeyI);
    input.buttons.clear_just_pressed(MouseButton::Right);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;
    use kilowatt_tycoon::components::{PlugPhase, VehicleType};

    #[test]
    fn inlet_tracks_the_vehicle_on_this_lead_for_the_whole_visit() {
        let mut world = World::new();
        world.init_resource::<TechnicianState>();
        world.init_resource::<super::super::handling::Handling>();
        let mut service = SystemState::<Service>::new(&mut world);
        let ac = world.spawn_empty().id();
        let other = world.spawn_empty().id();
        for (vehicle_type, inlet) in [
            (VehicleType::Sedan, Family::Ccs1),
            (VehicleType::Pickup, Family::Ccs1),
            (VehicleType::Scooter, Family::J1772),
            (VehicleType::Motorcycle, Family::J1772),
        ] {
            let driver = world
                .spawn(Driver {
                    vehicle_type,
                    ..default()
                })
                .id();
            for phase in [PlugPhase::Fitting, PlugPhase::Seated, PlugPhase::Returning] {
                world
                    .entity_mut(driver)
                    .insert(ConnectorOperation { charger: ac, phase });
                let visit = service.get(&world).unwrap();
                assert_eq!(visit.inlet_for(ac, Family::J1772), inlet);
                assert_eq!(visit.inlet_for(other, Family::J1772), Family::J1772);
            }
            world.despawn(driver);
            assert_eq!(
                service.get(&world).unwrap().inlet_for(ac, Family::J1772),
                Family::J1772
            );
        }
    }
}
