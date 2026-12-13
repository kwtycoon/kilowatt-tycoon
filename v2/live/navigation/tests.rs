use super::*;
use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};
use kilowatt_tycoon::ui::input::Interaction;

fn surface() -> Rect {
    // Simulate an open drawer on a viewport with unequal insets.
    Rect::from_corners(vec2(406., 80.), vec2(1500., 848.))
}

fn screen(orbit: &Orbit, area: Rect, p: Vec2) -> Vec2 {
    let camera = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
    let eye = camera.rotation.inverse() * (vec3(p.x, 0., p.y) - camera.translation);
    area.center() - vec2(eye.x, -eye.y) * (area.height() / (2. * (FOV * 0.5).tan() * eye.z))
}

#[test]
fn ground_drag_and_twist_keep_the_station_point_attached() {
    let area = surface();
    for (pitch, yaw) in [(0.31, 1.9), (0.76, -0.24), (1.52, 5.9)] {
        let mut orbit = Orbit {
            pitch,
            yaw,
            focus: vec3(13., 1.7, -2.5),
            distance: 31.,
            ..default()
        };
        let from = area.center() + vec2(189., 106.);
        let to = from + vec2(-220., 82.);
        let grabbed = ground(&orbit, area, from).unwrap();
        assert!(screen(&orbit, area, grabbed).distance(from) < 0.01);
        let mut nav = Navigation::default();
        nav.frame.pan = Some((from, to));
        nav.frame.pinch = 0.4;
        nav.frame.turn = vec2(0.4, 0.);
        nav.move_map(&mut orbit, area, 0.016, 3., false, false);
        assert!(screen(&orbit, area, grabbed).distance(to) < 0.01);
        assert!(orbit.distance < 21.);
    }
}

#[test]
fn wheel_keeps_the_bay_under_the_pointer_at_different_frame_rates() {
    let area = surface();
    let cursor = area.center() + vec2(251., -118.);
    for hz in [12, 30, 60, 144] {
        let mut view = Orbit::default();
        let at = ground(&view, area, cursor).unwrap();
        let mut nav = Navigation::default();
        nav.frame.zoom = 0.61;
        nav.frame.pointer = Some(cursor);
        for _ in 0..hz {
            nav.move_map(&mut view, area, 1. / hz as f32, 3.5, false, false);
            assert!(screen(&view, area, at).distance(cursor) < 0.02);
            nav.frame = default();
        }
        assert!((view.distance - view.fit * (-0.61_f32).exp()).abs() < 0.001);
        assert_eq!(nav.coast, 0.);
    }
}

#[test]
fn a_low_horizon_and_follow_zoom_never_throw_the_focus_across_the_map() {
    let mut view = Orbit {
        pitch: 0.15,
        distance: 8.,
        ..default()
    };
    let mut nav = Navigation::default();
    let sky = surface().center() - Vec2::Y * 370.;
    assert!(ground(&view, surface(), sky).is_none());
    nav.frame.zoom = 0.65;
    nav.frame.pointer = Some(sky);
    nav.move_map(&mut view, surface(), 0.033, 3.5, false, false);
    assert_eq!(view.focus, Vec3::ZERO);
    nav.frame.pointer = Some(surface().max);
    nav.move_map(&mut view, surface(), 0.033, 0.85, true, false);
    assert_eq!(view.focus, Vec3::ZERO);
    assert!(view.distance < 7.);
}

fn fixture() -> App {
    let mut app = App::new();
    app.insert_resource(State::new(AppState::Playing))
        .insert_resource(Scene {
            active: true,
            ..default()
        })
        .init_resource::<ViewMode>()
        .init_resource::<BuildState>()
        .init_resource::<TutorialState>()
        .init_resource::<VisitCamera>()
        .init_resource::<Patrol>()
        .init_resource::<Time<Real>>()
        .init_resource::<GamePointer>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseScroll>()
        .init_resource::<Touches>()
        .add_message::<PinchGesture>()
        .add_message::<RotationGesture>()
        .add_message::<TouchInput>()
        .add_systems(
            PreUpdate,
            touch_screen_input_system.in_set(bevy::input::InputSystems),
        )
        .add_systems(Update, read);
    app.world_mut().resource_mut::<BuildState>().selected_tool = BuildTool::Select;
    app.world_mut()
        .spawn((Window::default(), bevy::window::PrimaryWindow));
    app.world_mut().spawn((Orbit::default(), Camera::default()));
    app
}

fn finger(app: &mut App, id: u64, phase: TouchPhase, position: Vec2) {
    app.world_mut().write_message(TouchInput {
        phase,
        position,
        window: Entity::PLACEHOLDER,
        force: None,
        id,
    });
}

fn tap(app: &mut App, id: u64, phase: TouchPhase, position: Vec2) {
    *app.world_mut().resource_mut::<GamePointer>() = default();
    finger(app, id, phase, position);
    app.update();
}

fn elapse(app: &mut App, millis: u64) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(std::time::Duration::from_millis(millis));
}

fn right(app: &mut App, at: Vec2, down: bool, millis: u64) -> Motion {
    elapse(app, millis);
    let world = app.world_mut();
    world
        .query::<&mut Window>()
        .single_mut(world)
        .unwrap()
        .set_cursor_position(Some(at));
    *world.resource_mut::<GamePointer>() = default();
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    if down {
        mouse.press(MouseButton::Right);
    } else {
        mouse.release(MouseButton::Right);
    }
    app.update();
    app.world().resource::<ViewMode>().nav.frame
}

#[test]
fn a_hero_tap_posts_once_but_a_hold_steers_before_release_and_never_posts() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Patrol>().choosing = true;
    let a = vec2(420., 305.);
    let b = a + vec2(215., -33.);
    assert!(right(&mut app, a, true, 0).steering.is_none());
    assert!(right(&mut app, a, false, 70).steering.is_none());
    assert!(app.world().resource::<GamePointer>().just_pressed);
    assert!(right(&mut app, a, true, 1).steering.is_none());
    assert!(right(&mut app, a, true, 80).steering.is_none());
    for at in [a, b, a, b] {
        let frame = right(&mut app, at, true, 50);
        assert_eq!(frame.steering, Some(at));
        assert!(!frame.panning() && !frame.adjusting());
        assert!(!app.world().resource::<GamePointer>().just_pressed);
    }
    for _ in 0..2 {
        let frame = right(&mut app, a, false, 16);
        assert!(frame.steering.is_none() && !frame.adjusting());
        assert!(!app.world().resource::<GamePointer>().just_pressed);
    }
}

#[test]
fn immediate_right_drag_orbits_the_map_but_steers_with_shift() {
    let mut app = fixture();
    let a = vec2(400., 210.);
    let b = a + Vec2::X * 100.;
    right(&mut app, a, true, 0);
    let pan = right(&mut app, b, true, 20);
    assert!(pan.adjusting() && pan.steering.is_none());
    right(&mut app, b, false, 30);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    right(&mut app, a, true, 0);
    let run = right(&mut app, b, true, 20);
    assert_eq!(run.steering, Some(b));
    assert!(!run.adjusting());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ShiftLeft);
    assert!(right(&mut app, b, true, 10).steering.is_none());
    right(&mut app, b, false, 10);
    assert!(!app.world().resource::<GamePointer>().just_pressed);
}

#[test]
fn switching_sites_losing_focus_or_leaving_hero_mode_cancels_the_hold() {
    for interrupt in 0..4 {
        let mut app = fixture();
        let at = vec2(500., 310.);
        app.world_mut().resource_mut::<Patrol>().choosing = true;
        right(&mut app, at, true, 0);
        assert_eq!(right(&mut app, at, true, 150).steering, Some(at));
        let world = app.world_mut();
        match interrupt {
            0 => world.resource_mut::<Scene>().site = Some(super::super::SiteId(9)),
            1 => {
                world
                    .query::<&mut Window>()
                    .single_mut(world)
                    .unwrap()
                    .focused = false
            }
            2 => world.resource_mut::<Patrol>().choosing = false,
            _ => world.resource_mut::<ViewMode>().manage = true,
        }
        assert!(right(&mut app, at, true, 50).steering.is_none());
        assert!(right(&mut app, at, false, 50).steering.is_none());
        assert!(!app.world().resource::<GamePointer>().just_pressed);
    }
}

#[test]
fn touch_can_hold_to_steer_drag_to_pan_or_pinch_to_take_over() {
    use TouchPhase::*;
    let mut app = fixture();
    app.world_mut().resource_mut::<Patrol>().choosing = true;
    let a = vec2(420., 210.);
    let b = a + Vec2::X * 90.;
    let frame = |app: &App| app.world().resource::<ViewMode>().nav.frame;
    tap(&mut app, 1, Started, a);
    tap(&mut app, 1, Moved, b);
    assert!(frame(&app).panning());
    elapse(&mut app, 500);
    tap(&mut app, 1, Moved, a);
    assert!(frame(&app).panning() && frame(&app).steering.is_none());
    tap(&mut app, 1, Ended, a);
    tap(&mut app, 2, Started, a);
    elapse(&mut app, 260);
    app.update();
    assert_eq!(frame(&app).steering, Some(a));
    tap(&mut app, 2, Moved, b);
    assert_eq!(frame(&app).steering, Some(b));
    tap(&mut app, 3, Started, a);
    assert!(frame(&app).steering.is_none());
    tap(&mut app, 3, Ended, a);
    tap(&mut app, 2, Ended, b);
    assert!(!app.world().resource::<GamePointer>().just_pressed);
}

#[test]
fn a_pinch_cannot_select_the_bay_under_either_finger() {
    use TouchPhase::*;
    let mut app = fixture();
    let at = vec2(250., 270.);
    tap(&mut app, 9, Started, at);
    assert!(!app.world().resource::<GamePointer>().just_pressed);
    tap(&mut app, 2, Started, at + Vec2::X * 98.);
    tap(&mut app, 2, Moved, at + vec2(151., 18.));
    let frame = app.world().resource::<ViewMode>().nav.frame;
    assert!(frame.pinch > 0.3 && frame.panning() && frame.turn.x.abs() > 0.1);
    for finger in [9, 2] {
        tap(&mut app, finger, Ended, at);
        assert!(!app.world().resource::<GamePointer>().just_pressed);
    }
    tap(&mut app, 2, Started, at);
    tap(&mut app, 2, Ended, at);
    assert!(app.world().resource::<GamePointer>().just_pressed);
}

#[test]
fn the_ui_owns_a_drag_that_starts_on_it_and_the_next_map_drag_cannot_order() {
    use TouchPhase::*;
    let mut app = fixture();
    let ui = app.world_mut().spawn(Interaction::Pressed).id();
    let at = vec2(420., 360.);
    tap(&mut app, 1, Started, at);
    app.world_mut().despawn(ui);
    tap(&mut app, 1, Moved, at + Vec2::X * 120.);
    assert!(!app.world().resource::<ViewMode>().nav.frame.panning());
    tap(&mut app, 1, Ended, at);
    assert!(!app.world().resource::<GamePointer>().just_pressed);
    tap(&mut app, 2, Started, at);
    tap(&mut app, 2, Moved, at - Vec2::Y * 88.);
    assert!(app.world().resource::<ViewMode>().nav.frame.panning());
    tap(&mut app, 2, Ended, at);
    assert!(!app.world().resource::<GamePointer>().just_pressed);
}

#[test]
fn a_photo_consumes_exit_taps_but_not_the_opening_finger_a_drag_or_a_pinch() {
    use super::super::{management::EnergyView, photo};
    use TouchPhase::*;
    use kilowatt_tycoon::resources::{MultiSiteManager, SelectedChargerEntity};
    let mut app = fixture();
    app.init_resource::<MultiSiteManager>()
        .init_resource::<SelectedChargerEntity>()
        .init_resource::<EnergyView>()
        .add_systems(Update, photo::toggle.before(read));
    let hud = app
        .world_mut()
        .spawn((Camera::default(), IsDefaultUiCamera))
        .id();
    let button = app
        .world_mut()
        .spawn((photo::PhotoButton, Interaction::Pressed))
        .id();
    let photo_active = |app: &App| {
        let active = app.world().resource::<ViewMode>().photo.is_some();
        assert_ne!(app.world().get::<Camera>(hud).unwrap().is_active, active);
        assert!(!app.world().resource::<GamePointer>().just_pressed);
        active
    };
    let at = vec2(260., 170.);
    tap(&mut app, 1, Started, at);
    tap(&mut app, 1, Ended, at);
    assert!(photo_active(&app));
    tap(&mut app, 2, Started, at);
    tap(&mut app, 2, Moved, at + Vec2::X * 80.);
    tap(&mut app, 2, Moved, at);
    tap(&mut app, 2, Ended, at);
    assert!(photo_active(&app));
    tap(&mut app, 3, Started, at);
    tap(&mut app, 4, Started, at + Vec2::X * 60.);
    tap(&mut app, 4, Moved, at + Vec2::X * 120.);
    assert!(app.world().resource::<ViewMode>().nav.frame.pinch > 0.);
    tap(&mut app, 4, Ended, at);
    tap(&mut app, 3, Ended, at);
    assert!(photo_active(&app));
    // A browser tap can start and finish between two rendered frames.
    finger(&mut app, 5, Started, at);
    finger(&mut app, 5, Ended, at);
    app.update();
    assert!(!photo_active(&app));
    *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
    app.update();
    tap(&mut app, 6, Started, at);
    assert!(photo_active(&app));
    tap(&mut app, 6, Ended, at);
    assert!(!photo_active(&app));
}

#[test]
fn quick_tap_takes_priority_over_a_parked_mouse_on_the_picker_and_lot() {
    let mut app = fixture();
    let old = vec2(412., 183.);
    let at = vec2(122., 237.);
    let mut window = app.world_mut().query::<&mut Window>();
    window
        .single_mut(app.world_mut())
        .unwrap()
        .set_cursor_position(Some(old));
    app.add_plugins(kilowatt_tycoon::helpers::PointerPlugin)
        .add_message::<bevy::window::WindowEvent>()
        .add_systems(
            PreUpdate,
            (move |w: Single<&Window>| assert_eq!(w.cursor_position(), Some(at)))
                .in_set(bevy::ui::UiSystems::Focus),
        );
    for (id, active) in [(42, false), (43, true)] {
        app.world_mut().resource_mut::<Scene>().active = active;
        finger(&mut app, id, TouchPhase::Started, at);
        finger(&mut app, id, TouchPhase::Ended, at);
        app.update();
        assert_eq!(
            window.single(app.world()).unwrap().cursor_position(),
            Some(old)
        );
    }
}

#[test]
fn dragging_a_cart_owns_the_pointer_until_drop_or_cancel() {
    let mut app = fixture();
    let handle = vec2(222., 246.);
    let bay = vec2(596., 295.);
    let frame = |app: &App| app.world().resource::<ViewMode>().nav.frame;
    let mut patrol = app.world_mut().resource_mut::<Patrol>();
    patrol.choosing = true;
    patrol.cart.tag = Some(Rect::from_center_size(handle, vec2(121., 36.)));
    tap(&mut app, 1, TouchPhase::Started, handle);
    elapse(&mut app, 450);
    tap(&mut app, 1, TouchPhase::Moved, bay);
    assert_eq!(frame(&app).cart, Some(CartGesture::Hold(bay)));
    assert!(!frame(&app).panning() && frame(&app).steering.is_none());
    tap(&mut app, 1, TouchPhase::Canceled, bay);
    assert_eq!(frame(&app).cart, None);
    tap(&mut app, 2, TouchPhase::Started, handle);
    // Bevy stores the last motion sample when the finger lifts.
    tap(&mut app, 2, TouchPhase::Moved, bay);
    tap(&mut app, 2, TouchPhase::Ended, bay);
    assert_eq!(frame(&app).cart, Some(CartGesture::Drop(bay)));
    assert!(!app.world().resource::<GamePointer>().just_pressed);
    app.update();
    assert!(frame(&app).cart.is_none());
    tap(&mut app, 5, TouchPhase::Started, handle);
    tap(&mut app, 5, TouchPhase::Ended, handle);
    assert_eq!(frame(&app).cart, Some(CartGesture::Select));
    tap(&mut app, 3, TouchPhase::Started, handle);
    tap(&mut app, 4, TouchPhase::Started, bay);
    tap(&mut app, 4, TouchPhase::Ended, bay);
    tap(&mut app, 3, TouchPhase::Ended, bay);
    assert_eq!(frame(&app).cart, None);
}
