//! Exercise the shared camera and hero inputs on the actual station. All
//! placements and clicks use the same projection as a live work order.
use super::*;
use crate::live::{
    Orbit, Scene, ViewMode, charger, equipment,
    host::{Host, Patrol, VisitCamera},
};
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Resource, Default)]
struct Trial {
    step: u32,
    frames: u32,
    shots: usize,
    pending: Option<&'static str>,
    cursor: Vec2,
    grabbed: Vec2,
    origin: Vec3,
    start: Orbit,
    walking: Vec3,
    guard: Option<Entity>,
    arrival: Option<u32>,
    behind: bool,
    finished: bool,
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .init_resource::<Trial>()
    .add_systems(
        Update,
        play.after(drive)
            .before(crate::live::garage::control)
            .before(crate::live::photo::toggle)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, verify);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn play(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    (sites, game, scene): (Res<MultiSiteManager>, Res<GameState>, Res<Scene>),
    mut mode: ResMut<ViewMode>,
    (visit, patrol, hero): (Res<VisitCamera>, Res<Patrol>, Res<HeroAssignment>),
    position: Query<&Transform, With<Host>>,
    orbit: Single<&Orbit>,
    projection: WorldProjection,
    mut window: Single<&mut Window>,
    (mut mouse, mut pointer, mut wheel): (
        ResMut<ButtonInput<MouseButton>>,
        ResMut<GamePointer>,
        ResMut<AccumulatedMouseScroll>,
    ),
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut selection: ResMut<SelectedChargerEntity>,
    units: Query<(Entity, &Charger)>,
    mut buttons: Query<(&Name, &ComputedNode, &mut Interaction), With<Button>>,
) {
    if run.frame < PLAN.len() + 48 || trial.finished {
        return;
    }
    let Ok(host) = position.single() else { return };
    let view = projection.active().unwrap();
    let rect = view.playable_rect().unwrap();
    let site = sites.active_site().unwrap();
    let at = |x, y| SiteGrid::grid_to_world(x, y) + site.world_offset();
    let screen = |world: Vec2, height: f32| view.screen(world.extend(0.), height).unwrap();
    let mut click = |name: &str| {
        let (_, _, mut press) = buttons
            .iter_mut()
            .find(|(n, size, _)| n.as_str() == name && !size.is_empty())
            .unwrap_or_else(|| panic!("missing control {name}"));
        *press = Interaction::Pressed;
    };
    let mut point = |p: Vec2, button, down: bool| {
        window.set_cursor_position(Some(p));
        if down {
            mouse.press(button);
        } else {
            mouse.release(button);
        }
        pointer.screen_position = Some(p);
        pointer.pressed = mouse.pressed(MouseButton::Left);
        pointer.just_pressed = mouse.just_pressed(MouseButton::Left);
        pointer.just_released = mouse.just_released(MouseButton::Left);
    };
    let mut zoom = |amount| {
        wheel.unit = MouseScrollUnit::Line;
        wheel.delta = Vec2::Y * amount;
    };
    use KeyCode::*;
    use MouseButton::{Left, Right};
    trial.step += 1;
    let n = trial.step;
    match n {
        1 => {
            selection.0 = None;
            mode.drawer = false;
            mode.reset = true;
            trial.origin = host.translation;
            trial.guard = Some(
                units
                    .iter()
                    .find(|(_, c)| c.grid_position == Some((4, 9)))
                    .unwrap()
                    .0,
            );
        }
        5 => {
            trial.start = **orbit;
            trial.pending = Some("map");
            trial.cursor = screen(at(6, 9), 1.);
            trial.grabbed = view.world_at(trial.cursor).unwrap();
            point(trial.cursor, Left, true);
        }
        6 => {
            assert!(selection.0.is_none(), "press selected a bay before release");
            trial.cursor += vec2(81., 49.);
            point(trial.cursor, Left, true);
        }
        7 => point(trial.cursor, Left, false),
        8 | 25 => {
            assert!(
                selection.0.is_none() && !mode.follow.enabled,
                "pan became a tap"
            );
            let delta = screen(trial.grabbed, 0.).distance(trial.cursor);
            assert!(delta < 1., "map under cursor slipped by {delta} pixels");
            if n == 8 {
                assert!(orbit.focus.distance(trial.start.focus) > 1.);
                zoom(4.);
            } else {
                assert!(orbit.distance < 0.65 * trial.start.distance);
                trial.pending = Some("zoom");
            }
        }
        26 => point(trial.cursor, Right, true),
        27 => point(trial.cursor + vec2(94., -46.), Right, true),
        28 => point(trial.cursor + vec2(94., -46.), Right, false),
        29 => {
            assert!(selection.0.is_none());
            assert!(orbit.yaw < trial.start.yaw - 0.5 && orbit.pitch < trial.start.pitch - 0.2);
            trial.pending = Some("orbit");
            keys.press(Home);
        }
        30 => keys.release(Home),
        57 => {
            assert!(orbit.focus.distance(trial.start.focus) < 0.03);
            assert!((orbit.distance - trial.start.distance).abs() < 0.05);
            click("Find hero");
        }
        83 => {
            assert!(visit.meeting());
            assert!(host.translation.distance(trial.origin) < 0.01);
            trial.pending = Some("hero");
            point(rect.center(), Left, true);
        }
        84 => point(rect.center() + vec2(50., 64.), Left, true),
        85 => point(rect.center() + vec2(50., 64.), Left, false),
        86 => {
            zoom(-4.);
            keys.press(KeyE);
        }
        95 => keys.release(KeyE),
        106 => {
            assert!(visit.meeting() && orbit.distance > 6. && orbit.pitch > 0.42);
            assert!(patrol.destination().is_none());
            assert!(
                host.translation.distance(trial.origin) < 0.01,
                "rotating walked the hero"
            );
            trial.start = **orbit;
            keys.press(KeyW);
        }
        123 => trial.pending = Some("walk"),
        126 => {
            trial.walking = host.translation;
            assert!(
                visit.meeting() && host.translation.distance(trial.origin) > 0.8,
                "W should move the hero along the sidewalk"
            );
            assert!(
                orbit.focus.xz().distance(host.translation.xz()) < 0.12,
                "lost the walking hero"
            );
            keys.release(KeyW);
        }
        138 => {
            assert!(
                trial.walking.distance(host.translation) < 0.01,
                "continued walking on key up"
            );

            // Keep the button down at one fixed screen position, then
            // steer back along the same sidewalk without releasing.
            trial.start = **orbit;
            trial.cursor = screen(
                view.site.unwrap().world(orbit.focus + Vec3::Z * 1.6),
                orbit.focus.y,
            );
            assert!(rect.contains(trial.cursor));
            point(trial.cursor, Right, true);
        }
        139..=149 => {
            point(trial.cursor, Right, true);
            if n == 149 {
                let run = host.translation - trial.walking;
                assert!(
                    run.z > 1.2 && run.x.abs() < 0.15,
                    "held button never ran along the sidewalk {run:?}"
                );
                assert!(patrol.destination().is_none() && hero.target().is_none());
                trial.pending = Some("running");
            }
        }
        150 => {
            trial.walking = host.translation;
            trial.cursor = screen(
                view.site.unwrap().world(orbit.focus - Vec3::Z * 1.6),
                orbit.focus.y,
            );
            point(trial.cursor, Right, true);
        }
        151..=157 => point(trial.cursor, Right, true),
        158 => {
            let run = host.translation - trial.walking;
            assert!(
                run.z < -1.2 && run.x.abs() < 0.15,
                "pointer did not steer back {run:?}"
            );
            trial.walking = host.translation;
            point(trial.cursor, Right, false);
        }
        170 => {
            assert!(
                visit.meeting() && (orbit.yaw - trial.start.yaw).abs() < 0.01,
                "steering rotated the view"
            );
            assert!(
                host.translation.distance(trial.walking) < 0.01,
                "continued running on release"
            );
            assert!(
                patrol.destination().is_none() && hero.target().is_none() && selection.0.is_none(),
                "a run became an order"
            );
            // Cross the former invisible strip between the public sidewalk
            // and the open transformer verge, without steering to the gate.
            trial.walking = host.translation;
            trial.cursor = screen(
                view.site.unwrap().world(orbit.focus + Vec3::X * 1.35),
                orbit.focus.y,
            );
            assert!(rect.contains(trial.cursor));
            point(trial.cursor, Right, true);
        }
        171..=193 => point(trial.cursor, Right, true),
        194 => {
            point(trial.cursor, Right, false);
            let run = host.translation - trial.walking;
            assert!(run.x > 2.0 && run.z.abs() < 0.2, "blocked verge {run:?}");
            assert!((host.translation.y - crate::live::terrain::LAWN_TOP).abs() < 0.003);
            trial.pending = Some("lawn");
        }
        200 => {
            keys.press(Escape);
        }
        201 => keys.release(Escape),
        227 => {
            assert!(
                !visit.meeting()
                    && orbit.focus.length() < 0.05
                    && (orbit.distance - orbit.fit).abs() < 0.05
            );
            keys.press(ShiftLeft);
            trial.cursor = screen(at(4, 9), 1.);
            point(trial.cursor, Left, true);
        }
        228 => point(trial.cursor, Left, false),
        229 => keys.release(ShiftLeft),
        233 => {
            assert!(patrol.walking_to(trial.guard.unwrap()) && hero.target().is_none());
            trial.pending = Some("route");
        }
        235 => click("Stop here"),
        236 => {
            trial.walking = host.translation;
        }
        240 => {
            assert!(trial.walking == host.translation && hero.target().is_none());
            keys.press(KeyH);
        }
        241 => {
            keys.release(KeyH);
            point(trial.cursor, Left, true);
        }
        242 => point(trial.cursor, Left, false),
        246 => {
            assert!(patrol.walking_to(trial.guard.unwrap()));
            keys.press(KeyO);
        }
        247 => keys.release(KeyO),
        274 => {
            assert!(visit.meeting() && hero.target().is_none());
            trial.pending = Some("follow");
        }
        275.. => {
            let unit = trial.guard.unwrap();
            if hero.guards(site.id, unit) {
                assert!(selection.0.is_none() && !mode.follow.enabled);
                assert!(game.ledger.verify_cash(game.cash).is_ok());
                let elapsed = n - *trial.arrival.get_or_insert(n);
                if (166..=193).contains(&elapsed) {
                    assert!(!visit.meeting());
                    match elapsed {
                        166 => keys.release(KeyO),
                        193 => click("Find hero"),
                        _ => {}
                    }
                    return;
                }
                assert!(visit.meeting());
                let (_, c) = units.get(unit).unwrap();
                let base = equipment::mounting(&scene, site, c.grid_position.unwrap());
                let size = charger::size(equipment::model_for(c));
                // Use the solid cabinet itself, independently of any padding,
                // angle choices or avoidance tests used by the camera.
                let blocked = |eye: Vec3, height: f32| {
                    use bevy::shape::{Aabb3d, RayCast3d};
                    let origin = base.rotation.inverse() * (eye - base.translation);
                    let offset =
                        base.rotation.inverse() * (host.translation + Vec3::Y * height - eye);
                    let half = vec3(size.width, size.height, size.depth) * 0.5;
                    RayCast3d::new(origin, Dir3::new(offset).unwrap(), offset.length())
                        .aabb_intersection_at(&Aabb3d::new(Vec3::Y * half.y, half))
                        .is_some()
                };
                for h in [0.55, 0.96, 1.52] {
                    assert!(
                        !blocked(orbit.eye(), h),
                        "cabinet hides the hero at step {n}, height {h}, yaw {} pitch {}",
                        orbit.yaw,
                        orbit.pitch
                    );
                }
                match elapsed {
                    26 => {
                        trial.start = **orbit;
                        trial.pending = Some("guard");
                    }
                    27 => keys.press(KeyE),
                    28..=142 => {
                        let flat = Orbit {
                            pitch: 0.15,
                            ..**orbit
                        };
                        let front = (base.translation - host.translation).xz().normalize();
                        let camera = (orbit.eye() - host.translation).xz().normalize();
                        if !trial.behind && front.dot(camera) > 0.995 && blocked(flat.eye(), 0.96) {
                            assert!(orbit.pitch > 0.55);
                            trial.pending = Some("behind-charger");
                            trial.behind = true;
                        }
                    }
                    143 => keys.release(KeyE),
                    164 => {
                        assert!(trial.behind, "the sweep never looked through the charger");
                        assert!(
                            orbit.yaw - trial.start.yaw > 6.2,
                            "the player lost control of the orbit"
                        );
                        assert!(
                            orbit.pitch < 0.4,
                            "the view stayed overhead after clearing the charger"
                        );
                        trial.pending = Some("clear");
                    }
                    165 => keys.press(KeyO),
                    220 => {
                        assert!(orbit.pitch < 0.5, "a hero click should find the open aisle");
                        assert!(orbit.focus.xz().distance(host.translation.xz()) < 0.6);
                        trial.pending = Some("hero-click");
                        trial.finished = true;
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn verify(
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
    mut trial: ResMut<Trial>,
    mut exit: MessageWriter<AppExit>,
) {
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    trial.frames += 1;
    assert!(trial.frames < 1500, "navigation stalled at {}", trial.step);
    if let Some(name) = trial.pending.take() {
        println!("Navigation {}  {name}", trial.step);
        trial.shots += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(super::save_still("navigation", format!("{name}.png")))
            .observe(|_: On<ScreenshotCaptured>, mut t: ResMut<Trial>| t.shots -= 1);
    }
    if trial.finished && trial.shots == 0 {
        println!(
            "Verified cursor pan and zoom, orbit, Home, hero focus, direct walk, hold to run, reverse, release, sidewalk to lawn, map return, quick redirect, stop, guard on arrival, a full unobstructed orbit and hero re-selection at the live charger."
        );
        exit.write(AppExit::Success);
    }
}
