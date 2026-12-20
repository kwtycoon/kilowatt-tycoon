//! A press belongs to a tap, the camera or direct hero movement. Only a
//! press that never became a gesture can order a visit on release.
use super::{
    Orbit, Scene, ViewMode,
    host::{Patrol, Stride, VisitCamera},
    management::BlockingModal,
};
use bevy::{
    input::{
        gestures::{PinchGesture, RotationGesture},
        mouse::{AccumulatedMouseScroll, MouseScrollUnit},
        touch::Touch,
    },
    prelude::*,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    helpers::GamePointer,
    resources::{BuildState, BuildTool, TutorialState},
    states::{AppState, SetupStep},
    systems::world_input_enabled,
    ui::radial_menu::RadialMenuDismissLayer,
};

pub(super) const FOV: f32 = 0.63;
pub(super) const TOUCH_SLOP: f32 = 9.;

/// In WebGL a tap can start and end before the next frame. Bevy's focus
/// pass sees a press but no active finger, or picks a stale mouse position
/// on hybrid devices. Supply the real tap only for that pass, letting Bevy
/// handle z-order, clipping, pressed state and release as usual. The picker
/// and save confirmation need this while the lot camera is inactive.
#[derive(Resource, Default)]
pub(super) struct TouchFocus(Option<Option<Vec2>>);

pub(super) fn touch_focus(
    touches: Res<Touches>,
    mut focus: ResMut<TouchFocus>,
    mut window: Single<&mut Window>,
) {
    if !touches.any_just_pressed() || touches.any_just_canceled() {
        return;
    }
    let mut contacts = touches.iter().chain(touches.iter_just_released());
    if let Some(touch) = contacts.next()
        && contacts.next().is_none()
        && touches.just_pressed(touch.id())
    {
        focus.0 = Some(window.cursor_position());
        window
            .bypass_change_detection()
            .set_cursor_position(Some(touch.start_position()));
    }
}

pub(super) fn restore_cursor(mut focus: ResMut<TouchFocus>, mut window: Single<&mut Window>) {
    if let Some(cursor) = focus.0.take() {
        window.bypass_change_detection().set_cursor_position(cursor);
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    pub frame: Motion,
    drag: Option<Drag>,
    pair: Option<Pair>,
    multi_touch: bool,
    // Wheel ticks are discrete. Resolve them in log space so the last
    // fraction of a turn travels just as far at 30 Hz and at 120 Hz.
    coast: f32,
    anchor: Option<Vec2>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CartGesture {
    Select,
    Hold(Vec2),
    Drop(Vec2),
}

#[derive(Default, Clone, Copy)]
pub(super) struct Motion {
    pan: Option<(Vec2, Vec2)>,
    pub turn: Vec2,
    pub steering: Option<Vec2>,
    pub cart: Option<CartGesture>,
    pub stride: Option<Stride>,
    pub zoom: f32,
    pointer: Option<Vec2>,
    pinch: f32,
}

impl Motion {
    pub fn panning(self) -> bool {
        self.pan.is_some_and(|(from, to)| from != to)
    }
    pub fn adjusting(self) -> bool {
        self.zoom != 0. || self.pinch != 0. || self.turn != Vec2::ZERO
    }
    pub fn magnification(self) -> f32 {
        self.zoom + self.pinch
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeroControl {
    View,
    Tool,
    Shortcut,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gesture {
    Pending,
    Camera,
    Cart,
    Run,
}

struct Drag {
    site: Option<super::SiteId>,
    button: MouseButton,
    touch: Option<u64>,
    start: Vec2,
    last: Vec2,
    orbit: bool,
    hero: Option<HeroControl>,
    started: f64,
    gesture: Gesture,
}

impl Drag {
    fn update(&mut self, at: Vec2, now: f64, down: bool, frame: &mut Motion) {
        let slop = if self.touch.is_some() { TOUCH_SLOP } else { 5. };
        let moved = self.start.distance_squared(at) >= slop * slop;
        if self.gesture == Gesture::Cart {
            frame.cart = Some(if down {
                CartGesture::Hold(at)
            } else if moved {
                CartGesture::Drop(at)
            } else {
                CartGesture::Select
            });
            return;
        }
        if self.gesture == Gesture::Pending {
            // Right-drag steers immediately. A stationary press has a short
            // grace period for a destination tap. With a finger or primary
            // button, dragging before the hold threshold still moves the camera.
            let right = self.button == MouseButton::Right;
            let held = now - self.started >= if right { 0.12 } else { 0.24 };
            if self.hero.is_some() && (down && held || right && moved) {
                self.gesture = Gesture::Run;
            } else if moved {
                self.gesture = Gesture::Camera;
            } else {
                return;
            }
        }
        if self.gesture == Gesture::Run {
            frame.steering = down.then_some(at);
            return;
        }
        if self.orbit {
            frame.turn = (at - self.last) * vec2(-0.006, 0.005);
        } else {
            frame.pan = Some((self.last, at));
        }
        self.last = at;
    }
}

#[derive(Clone, Copy)]
struct Pair {
    ids: (u64, u64),
    center: Vec2,
    span: Vec2,
}

impl Pair {
    fn new(a: &Touch, b: &Touch) -> Self {
        // Touches are not iterated in finger order.
        let (a, b) = if a.id() < b.id() { (a, b) } else { (b, a) };
        Self {
            ids: (a.id(), b.id()),
            center: (a.position() + b.position()) * 0.5,
            span: b.position() - a.position(),
        }
    }

    fn motion(self, next: Self, locked: bool) -> Motion {
        if self.ids != next.ids || self.span.length().min(next.span.length()) < 12. {
            return Motion::default();
        }
        Motion {
            pan: (!locked).then_some((self.center, next.center)),
            // Twisting the fingers rotates the lot about the pinch center.
            turn: Vec2::X * self.span.angle_to(next.span),
            pinch: (next.span.length() / self.span.length())
                .ln()
                .clamp(-0.7, 0.7),
            ..default()
        }
    }
}

pub(super) fn viewport(window: &Window, camera: &Camera) -> Rect {
    camera.sub_camera_view.as_ref().map_or_else(
        || Rect::from_corners(Vec2::ZERO, window.size()),
        |sub| {
            let min = -sub.offset / window.scale_factor();
            Rect::from_corners(min, min + sub.full_size.as_vec2() / window.scale_factor())
        },
    )
}

pub(super) fn direction(keys: &ButtonInput<KeyCode>, arrows: bool) -> Vec2 {
    use KeyCode::*;
    let [up, left, down, right] = if arrows {
        [ArrowUp, ArrowLeft, ArrowDown, ArrowRight]
    } else {
        [KeyW, KeyA, KeyS, KeyD]
    };
    let axis = |p, n| f32::from(keys.pressed(p)) - f32::from(keys.pressed(n));
    vec2(axis(right, left), axis(down, up))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn read(
    mut mode: ResMut<ViewMode>,
    (scene, state, build): (Res<Scene>, Res<State<AppState>>, Res<BuildState>),
    (setup, tutorial): (Option<Res<SetupStep>>, Res<TutorialState>),
    modals: Query<(), BlockingModal>,
    (keys, mut mouse): (Res<ButtonInput<KeyCode>>, ResMut<ButtonInput<MouseButton>>),
    mut pointer: ResMut<GamePointer>,
    (touches, wheel): (Res<Touches>, Res<AccumulatedMouseScroll>),
    mut pinch: MessageReader<PinchGesture>,
    mut twist: MessageReader<RotationGesture>,
    ui: Query<&Interaction, Without<RadialMenuDismissLayer>>,
    (window, lens): (Single<&Window>, Single<&Camera, With<Orbit>>),
    (visit, patrol, time): (Res<VisitCamera>, Res<Patrol>, Res<Time<Real>>),
) {
    let magnify: f32 = pinch.read().map(|g| g.0).sum();
    let angle: f32 = twist.read().map(|g| g.0).sum();
    if !scene.active
        || mode.flat
        || mode.manage
        || mode.locations
        || *state.get() != AppState::Playing
        || !world_input_enabled(setup, Some(tutorial), modals)
    {
        mode.nav = default();
        return;
    }
    let area = viewport(&window, &lens);
    let photo = mode.photo.is_some();
    let locked = visit.meeting() && !photo;
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let hero = if alt || mode.drawer || mode.view_controls || mode.follow.enabled || photo {
        None
    } else if locked {
        Some(HeroControl::View)
    } else if patrol.choosing {
        Some(HeroControl::Tool)
    } else if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        Some(HeroControl::Shortcut)
    } else {
        None
    };
    let clear = photo || !ui.iter().any(|i| *i != Interaction::None);
    let over = |p: Vec2| clear && area.contains(p);
    let cart =
        !alt && !locked && !mode.drawer && !mode.view_controls && !mode.follow.enabled && !photo;
    let nav = &mut mode.nav;
    nav.frame = default();
    let mut fingers = touches.iter();
    let first = fingers.next();
    if let (Some(a), Some(b)) = (first, fingers.next()) {
        let pair = Pair::new(a, b);
        if let Some(last) = nav.pair {
            nav.frame = last.motion(pair, locked);
            nav.pair = Some(pair);
        } else if !nav.multi_touch && over(a.start_position()) && over(b.start_position()) {
            nav.pair = Some(pair);
        }
        nav.multi_touch = true;
        nav.drag = None;
        *pointer = default();
        return;
    }
    if nav.multi_touch || touches.any_just_canceled() {
        nav.pair = None;
        nav.drag = None;
        nav.multi_touch = first.is_some();
        *pointer = default();
        return;
    }
    let finger = first.or_else(|| touches.iter_just_released().next());
    let cursor = finger
        .map(Touch::position)
        .or_else(|| window.cursor_position());
    if let Some(at) = cursor.filter(|&at| over(at)) {
        let factor = match wheel.unit {
            MouseScrollUnit::Line => 0.14,
            MouseScrollUnit::Pixel => 0.0035,
        };
        nav.frame.zoom = (wheel.delta.y * factor + magnify).clamp(-0.85, 0.85);
        nav.frame.pointer = Some(at);
        nav.frame.turn.x = -angle.to_radians();
    }

    // Placement uses the original press and stroke. Right-click remains
    // the way to put a tool down. Middle drag still orbits while building.
    let select = build.selected_tool == BuildTool::Select && !photo;
    let press = if mouse.just_pressed(MouseButton::Middle) {
        Some(MouseButton::Middle)
    } else if select && mouse.just_pressed(MouseButton::Right) {
        Some(MouseButton::Right)
    } else if select
        && (finger.is_some_and(|f| touches.just_pressed(f.id()))
            || mouse.just_pressed(MouseButton::Left) && pointer.just_pressed)
    {
        Some(MouseButton::Left)
    } else {
        None
    };
    if let Some(button) = press {
        if button == MouseButton::Right {
            mouse.clear_just_pressed(button);
        }
        nav.drag = finger
            .map(Touch::start_position)
            .or(cursor)
            .filter(|&at| over(at))
            .map(|at| Drag {
                site: scene.site,
                button,
                touch: finger.map(Touch::id),
                start: at,
                last: at,
                orbit: button != MouseButton::Left || locked || alt,
                hero: hero.filter(|control| {
                    button == MouseButton::Right
                        || button == MouseButton::Left && *control != HeroControl::Shortcut
                }),
                started: time.elapsed_secs_f64(),
                gesture: if cart && button == MouseButton::Left && patrol.cart.grabs(at) {
                    Gesture::Cart
                } else {
                    Gesture::Pending
                },
            });
    }
    let Some(drag) = &mut nav.drag else { return };
    let down = drag.touch.map_or_else(
        || mouse.pressed(drag.button),
        |id| touches.get_pressed(id).is_some(),
    );
    let released = drag.touch.map_or_else(
        || mouse.just_released(drag.button),
        |id| touches.just_released(id),
    );
    // Losing the pointer or changing tools cannot turn a drag into a tap.
    let interrupted = (drag.hero.is_some() || drag.gesture == Gesture::Cart)
        && (hero != drag.hero
            || (window.visible && !window.focused)
            || keys.just_pressed(KeyCode::Escape)
            || keys.just_pressed(KeyCode::KeyO)
            || keys.just_pressed(KeyCode::KeyH));
    let valid = !interrupted
        && (drag.gesture != Gesture::Cart || (cart && (!released || cursor.is_some_and(over))))
        && drag.site == scene.site
        && cursor.is_some()
        && (down || released)
        && (select || drag.button == MouseButton::Middle);
    if drag.button == MouseButton::Left {
        pointer.just_pressed = false;
        pointer.pressed = false;
        pointer.just_released = false;
    }
    if let Some(at) = cursor.filter(|_| valid) {
        drag.update(
            at,
            time.elapsed_secs_f64(),
            down && !released,
            &mut nav.frame,
        );
        if released
            && drag.gesture == Gesture::Pending
            && drag.button != MouseButton::Middle
            && over(at)
        {
            *pointer = GamePointer {
                screen_position: Some(at),
                just_pressed: true,
                just_released: true,
                is_touch: drag.touch.is_some(),
                ..default()
            };
        }
    }
    if !valid || released {
        nav.drag = None;
    }
}

/// Cast through the optical center of the *playable* rectangle, including
/// sub-camera offsets. Cursor motion operates in metres on the ground.
/// Ignore rays into the sky or very far past the lot near the horizon.
fn ground(view: &Orbit, area: Rect, at: Vec2) -> Option<Vec2> {
    let uv = (at - area.center()) * (2. * (FOV * 0.5).tan() / area.height().max(1.));
    let (sin, cos) = view.pitch.sin_cos();
    let down = sin + uv.y * cos;
    if down <= 0.001 {
        return None;
    }
    let t = (view.focus.y + view.distance * sin) / down;
    if t > view.distance * 4. {
        return None;
    }
    let offset = vec3(uv.x * t, 0., view.distance * cos + (uv.y * sin - cos) * t);
    Some(view.focus.xz() + (Quat::from_rotation_y(view.yaw) * offset).xz())
}

impl Navigation {
    pub(super) fn stop(&mut self) {
        self.coast = 0.;
        self.anchor = None;
    }

    /// During a drag keep the same station point under the cursor. Pinches
    /// apply the zoom and the movement of their midpoint in one transform.
    pub(super) fn move_map(
        &mut self,
        orbit: &mut Orbit,
        area: Rect,
        dt: f32,
        closest: f32,
        locked: bool,
        photo: bool,
    ) {
        let motion = self.frame;
        if motion.pan.is_some() || motion.turn != Vec2::ZERO || motion.pinch != 0. {
            self.stop();
        }
        if motion.zoom != 0. {
            if self.coast.signum() != motion.zoom.signum() {
                self.coast = 0.;
            }
            self.coast = (self.coast + motion.zoom).clamp(-1., 1.);
            self.anchor = (!locked).then_some(motion.pointer).flatten();
        }
        let mut step = self.coast * (1. - (-22. * dt).exp());
        if (self.coast - step).abs() < 0.0001 {
            step = self.coast;
        }
        self.coast -= step;
        let old = *orbit;
        orbit.distance =
            (orbit.distance * (-step - motion.pinch).exp()).clamp(closest, orbit.fit * 1.2);
        orbit.yaw += motion.turn.x;
        if motion.turn.y != 0. {
            orbit.pitch =
                (orbit.pitch + motion.turn.y).clamp(if photo { 0.06 } else { 0.15 }, 1.52);
        }
        if locked {
            return;
        }
        let anchors = motion
            .pan
            .or_else(|| self.anchor.filter(|_| step != 0.).map(|at| (at, at)));
        let Some((from, to)) = anchors else { return };
        let delta = match (ground(&old, area, from), ground(orbit, area, to)) {
            (Some(a), Some(b)) => a - b,
            // Looking across the horizon, fall back to a drag parallel
            // to the view plane. Never launch the camera out of the lot.
            _ => {
                let d = (from - to) * old.distance * (FOV * 0.5).tan() * 2. / area.height().max(1.);
                (Quat::from_rotation_y(old.yaw) * vec3(d.x, 0., d.y)).xz()
            }
        };
        orbit.focus += vec3(delta.x, 0., delta.y);
    }
}

pub(super) fn drive(
    mode: &mut ViewMode,
    orbit: &mut Orbit,
    keys: &ButtonInput<KeyCode>,
    area: Rect,
    dt: f32,
    hero: bool,
    controls: bool,
) {
    if !controls {
        mode.nav.stop();
        return;
    }
    if hero {
        // The hero camera consumes orbit/zoom itself. Walking never pans
        // this second, independent view of the same world.
        mode.nav.stop();
        return;
    }
    let pan = (direction(keys, false) + direction(keys, true)).clamp_length_max(1.);
    let turn = f32::from(keys.pressed(KeyCode::KeyE)) - f32::from(keys.pressed(KeyCode::KeyQ));
    let motion = mode.nav.frame;
    let manual = motion.adjusting() || motion.panning() || turn != 0. || pan != Vec2::ZERO;
    if manual {
        mode.focus = None;
        mode.detail = None;
        mode.follow.manual = mode.follow.enabled;
    }
    if mode.focus.is_some() {
        mode.nav.stop();
        return;
    }
    if pan != Vec2::ZERO || turn != 0. {
        mode.nav.stop();
    }
    let tracking = mode.follow.enabled;
    let closest = mode.closest();
    mode.nav
        .move_map(orbit, area, dt, closest, tracking, mode.photo.is_some());
    let dt = dt.min(0.1);
    orbit.yaw += turn * dt * 1.45;
    let speed = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
        0.94
    } else {
        0.49
    };
    orbit.focus +=
        Quat::from_rotation_y(orbit.yaw) * vec3(pan.x, 0., pan.y) * orbit.distance * dt * speed;
}
#[cfg(test)]
mod tests;
