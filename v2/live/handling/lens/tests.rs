//! Sample the plan in both directions, including the actual eased response
//! of Orbit. A key frame can be clear with the lens still inside a wing
//! mirror from its previous position.
use super::super::tests::every_installation;
use super::*;
use crate::live::bay::PITCH;
use std::f32::consts::PI;

// Segment versus a vehicle envelope. Test the full line, not a handful
// of uniformly spaced points which could jump over the corner of a car.
fn hits(a: Vec3, b: Vec3, lo: Vec3, hi: Vec3) -> bool {
    let mut enter = 0_f32;
    let mut leave = 1_f32;
    for i in 0..3 {
        let delta = b[i] - a[i];
        if delta.abs() < 1e-6 {
            if !(lo[i]..=hi[i]).contains(&a[i]) {
                return false;
            }
        } else {
            let u = (lo[i] - a[i]) / delta;
            let v = (hi[i] - a[i]) / delta;
            enter = enter.max(u.min(v));
            leave = leave.min(u.max(v));
        }
    }
    enter <= leave
}

// How far from centre in a 16:9 image, with 1.0 at a frame edge.
fn framing(camera: Orbit, p: Vec3) -> f32 {
    coverage(camera, p, 16. / 9.)
}

fn coverage(camera: Orbit, p: Vec3, aspect: f32) -> f32 {
    let direction = (camera.focus - camera.eye()).normalize();
    let right = direction.cross(Vec3::Y).normalize();
    let up = right.cross(direction);
    let delta = p - camera.eye();
    let half_height = delta.dot(direction).max(0.001) * (0.63_f32 * 0.5).tan();
    (delta.dot(right).abs() / aspect).max(delta.dot(up).abs()) / half_height
}

const DT: f32 = 1. / 30.;

#[test]
fn rescue_keeps_the_rocker_and_socket_on_screen_during_contact_and_release() {
    use super::super::{Helper, latch::Handoff};
    every_installation(|kind, variant, plan| {
        let mut latch = Handoff::default();
        latch.waiting = Some(4.);
        let mark = plan.service_stance();
        let t = plan.hold_at();
        let waiting = latch.pose(plan, t).unwrap();
        let mut camera = plan.camera(&waiting, t, 1.);
        assert!(
            mark.translation
                .xz()
                .distance(waiting.root.translation.xz())
                > 0.60,
            "{kind:?} {variant:?} customer still in the way"
        );
        for i in 0..108 {
            if i < 84 {
                latch.attend(mark, Some(Helper::Operator), DT);
            } else {
                latch.released_at = latch.waiting;
                latch.free(DT);
            }
            let frame = latch.pose(plan, t).unwrap();
            camera.approach(plan.camera(&frame, t, 1.), DT);
            if !(42..=94).contains(&i) {
                continue;
            }
            let key = frame
                .plug
                .transform_point(charger::release_pad(plan.model, frame.latch));
            let grip = frame
                .plug
                .transform_point(charger::grip(plan.model).translation);
            for point in [key, grip, frame.plug.translation] {
                let score = coverage(camera, point, 4. / 3.);
                assert!(
                    score < 0.82,
                    "{kind:?} {variant:?} at {i} frame edge {score}"
                );
            }
            assert!(
                camera.distance < 1.2,
                "{kind:?} {variant:?} at {i}, distance {}",
                camera.distance
            );
            let out = frame.plug.rotation * Vec3::Z;
            assert!(
                (camera.eye() - frame.plug.translation).dot(out) > 0.12,
                "{kind:?} {variant:?} lens behind the panel"
            );
        }
    });
}

#[test]
fn both_faces_in_frame_after_stowing_the_lead() {
    use crate::live::handling::tests::plan_for;
    use kilowatt_tycoon::components::VehicleType::Compact;
    for row in [0., PI] {
        for reverse in [false, true] {
            let p = plan_for(Compact, Some(0), 3, row, reverse);
            let start = p.lift - 0.51;
            let mut camera = p.camera(&p.sample(start, true), start, 1.);
            let target = p
                .base
                .transform_point(crate::live::host::guard_post(p.side))
                + Vec3::Y * 1.53;
            let mut visible = 0;
            for i in 0..32 {
                let beat = i as f32 * DT;
                let t = start - beat;
                let mut frame = p.sample(t, true);
                frame.action.signal = Some(crate::live::people::Signal {
                    target,
                    amount: ease(beat, 0.02, 0.32),
                    beat,
                    wave: 0.,
                    urgent: false,
                    left: true,
                });
                camera.approach(p.camera(&frame, t, 1.), DT);
                let head = frame.root.translation + Vec3::Y * 1.54;
                let across = (camera.focus - camera.eye()).cross(Vec3::Y).normalize();
                if beat >= 0.5
                    && framing(camera, head) < 0.83
                    && framing(camera, target) < 0.83
                    && (head - target).dot(across).abs() > 0.53
                {
                    visible += 1;
                }
            }
            assert!(
                visible >= 10,
                "{row} reverse={reverse}: {visible} clear frames"
            );
        }
    }
}

#[test]
fn posted_operator_clears_the_walk_and_the_view_of_either_holster() {
    every_installation(|kind, _, plan| {
        let guard = plan
            .base
            .transform_point(crate::live::host::guard_post(plan.side));
        sweep(plan, |frame, t, _, _, camera| {
            let clearance = guard.xz().distance(frame.root.translation.xz());
            assert!(
                clearance > 0.55,
                "{kind:?} model {} t={t} passes {clearance:.3} m from guard",
                plan.model
            );
            if (plan.lift - 0.36..plan.take + 0.36).contains(&t) {
                let grip = frame.plug.mul_transform(charger::grip(plan.model));
                assert!(
                    !hits(
                        camera.eye() - guard,
                        grip.translation - guard,
                        vec3(-0.35, 0., -0.35),
                        vec3(0.35, 2.04, 0.35)
                    ),
                    "{kind:?} model {} t={t} guard obscures grip",
                    plan.model
                );
            }
        });
    });
}

fn sweep(plan: &Plan, mut test: impl FnMut(&HandlingPose, f32, bool, Orbit, Orbit)) {
    for returning in [false, true] {
        let initial = if returning { plan.end } else { 0. };
        let mut camera = plan.camera(&plan.sample(initial, returning), initial, 1.);
        for k in 0..=(plan.end / DT).ceil() as usize {
            let elapsed = (k as f32 * DT).min(plan.end);
            let t = if returning {
                plan.end - elapsed
            } else {
                elapsed
            };
            let frame = plan.sample(t, returning);
            let last = camera;
            camera.approach(plan.camera(&frame, t, 1.), DT);
            test(&frame, t, returning, last, camera);
        }
    }
}

#[test]
fn follow_keeps_the_handle_and_tail_visible_around_both_bumpers() {
    let mut fastest = 0_f32;
    let mut spin = 0_f32;
    let mut edge = 0_f32;
    every_installation(|kind, variant, plan| {
        let local = |p: Vec3| plan.base.rotation.inverse() * (p - plan.base.translation.with_y(0.));
        let reverse = (plan.base.rotation * Vec3::Z).dot(plan.body.rotation * Vec3::Z) < 0.;
        let neighbour = |a: Vec3, b: Vec3| {
            [-PITCH, PITCH]
                .into_iter()
                .any(|x| hits(a, b, vec3(x - 0.95, 0., 1.90), vec3(x + 0.95, 1.69, 6.1)))
        };
        sweep(plan, |frame, t, returning, last, camera| {
            let eye = local(camera.eye());
            let mark = || {
                format!(
                    "{kind:?}/{variant:?} unit {} reversed={reverse} return={returning} t={t:.3} {:?} at {eye:.3?}",
                    plan.model, frame.step
                )
            };
            assert!(eye.is_finite() && camera.pitch.abs() < PI * 0.5);
            let speed = camera.eye().distance(last.eye()) / DT;
            let angular = (camera.yaw - last.yaw).hypot(camera.pitch - last.pitch) / DT;
            fastest = fastest.max(speed);
            spin = spin.max(angular);
            assert!(
                speed < 8. && angular < 4.,
                "camera jump {speed} m/s {angular} rad/s {}",
                mark()
            );
            assert!(
                !neighbour(local(last.eye()), eye) && !neighbour(eye, local(camera.focus)),
                "adjacent car {}",
                mark()
            );
            if t < plan.lift - 0.1 {
                return;
            }
            for point in [
                charger::grip(plan.model).translation,
                charger::tail(plan.model),
            ] {
                let target = frame.plug.transform_point(point);
                let score = framing(camera, target);
                edge = edge.max(score);
                assert!(
                    !neighbour(eye, local(target)),
                    "lead hidden behind neighbour {}",
                    mark()
                );
                assert!(score <= 0.97, "off screen {score} {}", mark());
            }
            if (plan.lift..=plan.take).contains(&t) || (plan.align..=plan.seat).contains(&t) {
                assert!(camera.distance < 1.75, "missed close-up {}", mark());
            }
        });
    });
    println!("Follow maximums {fastest:.2} m/s, {spin:.2} rad/s and {edge:.2} of half-frame");
}

// The camera must see past the actual wheels, mirrors and cabin, including
// the narrow tractor hood. Keep just one accelerated vehicle mesh in memory.
#[test]
fn follow_keeps_the_flexible_lead_visible_past_vehicle_panels() {
    use crate::live::{
        equipment::lead::{Cable, Deployment, Suspension},
        traffic::geometry::Panels,
    };
    let mut cache = None;
    let mut worst = 0_f32;
    let mut at = String::new();
    let mut rays = 0;
    every_installation(|kind, variant, plan| {
        let key = (kind, variant);
        if cache.as_ref().is_none_or(|(old, _)| *old != key) {
            cache = Some((key, Panels::new(kind, variant)));
        }
        let panels = &cache.as_ref().unwrap().1;
        // Imported scale has already been applied by Panels.
        let local = |p: Vec3| plan.body.rotation.inverse() * (p - plan.body.translation);
        sweep(plan, |f, t, returning, last, camera| {
            let from = local(camera.eye());
            assert!(
                !panels.hits(local(last.eye()), from, 0.045),
                "eye entered {kind:?} at {t}"
            );
            if t < plan.lift - 0.1 {
                return;
            }
            // First tangent is attached to the ferrule: a fresh guide has
            // the same fixed endpoint and tangent as the integrated cable.
            let deploy = Deployment {
                plug: f.plug,
                latch: f.latch,
                side: f.side,
                actor: Some(f.root.translation),
                legs: None,
                engaged: f.stationed(),
                indicator: f.indicator(),
                pull: f.action.effort.max(0.),
                vehicle: Some((f.body, f.bounds)),
            }
            .local(plan.base, plan.model);
            let lead = Cable::suspended(
                plan.model,
                deploy,
                Suspension::for_vehicle(kind).pin(plan.model, deploy.side),
            );
            let shoulder = plan.base.transform_point(lead.points[charger::NODES - 2]);
            let handle = f
                .plug
                .transform_point(charger::grip(plan.model).translation);
            let tail = f.plug.transform_point(charger::tail(plan.model));
            for target in [handle, tail, shoulder] {
                let to = local(target);
                let edge = framing(camera, target);
                let hidden = panels.hits(from, to, 0.002);
                let score = if hidden { 2. } else { edge };
                rays += 1;
                if score > worst {
                    worst = score;
                    at = format!(
                        "{kind:?}/{variant:?} unit {} return={returning} t={t:.3} {:?} from {from:.3?} to {to:.3?}, hidden={hidden} screen={edge:.3}",
                        plan.model, f.step
                    );
                }
            }
        });
    });
    println!("Follow {rays} panel sight lines, worst at {at}");
    assert!(worst < 0.985, "lead visibility at {at}");
}

#[test]
fn cable_lens_contains_hoist_entire_curve_and_socket_in_both_rows() {
    use crate::live::{
        equipment::lead::{Cable, Deployment, Suspension},
        management::Bay,
        traffic::geometry::Panels,
    };
    use kilowatt_tycoon::components::VehicleType::Sedan;
    let mut cache = None;
    let neighbour = Panels::new(Sedan, Some(1));
    let next_z = PITCH - crate::live::traffic::fit(Sedan, Some(1)).pull_in(false);
    every_installation(|kind, variant, plan| {
        let key = (kind, variant);
        if cache.as_ref().is_none_or(|(old, _)| *old != key) {
            cache = Some((key, Panels::new(kind, variant)));
        }
        let panels = &cache.as_ref().unwrap().1;
        let local = |p: Vec3| plan.base.rotation.inverse() * (p - plan.base.translation);
        let body = |p: Vec3| plan.body.rotation.inverse() * (p - plan.body.translation);
        let model = plan.model;
        for t in [
            plan.lift,
            (plan.take + plan.cover) * 0.5,
            plan.cover,
            plan.align,
            plan.end,
        ] {
            let frame = plan.sample(t, false);
            let side = frame.side;
            let stored = t == plan.lift;
            let socket = local(plan.socket.translation);
            let bay = Bay {
                suspension: Suspension::for_vehicle(kind),
                base: plan.base,
                model,
                side,
                socket: (!stored).then_some(socket),
                plug: local(frame.plug.translation),
            };
            let line = if stored {
                charger::retracted(model, side)
            } else {
                let deployment = Deployment {
                    plug: frame.plug,
                    latch: frame.latch,
                    side,
                    actor: Some(frame.root.translation),
                    legs: None,
                    engaged: frame.stationed(),
                    indicator: frame.indicator(),
                    pull: frame.action.effort.max(0.),
                    vehicle: Some((frame.body, frame.bounds)),
                }
                .local(plan.base, model);
                Cable::suspended(model, deployment, bay.suspension.pin(model, side)).points
            };
            let points = charger::wire_path(model, &line);
            for aspect in [0.9, 4. / 3., 16. / 9.] {
                let shot = bay.profile(&line, aspect, 86.);
                let eye = local(shot.eye());
                let expected = if stored { side } else { socket.x.signum() };
                assert_eq!(eye.x.signum(), expected);
                let adjacent = vec3(expected * PITCH, -crate::live::bay::DECK, next_z);
                if !stored {
                    assert_eq!(local(bay.focus(false, 86.).eye()).x.signum(), expected);
                }
                let ends = [
                    bay.suspension.pin(model, side),
                    bay.plug,
                    bay.socket.unwrap_or(bay.plug),
                ];
                for &point in points.iter().chain(&ends) {
                    let target = plan.base.transform_point(point);
                    let edge = coverage(shot, target, aspect);
                    assert!(
                        edge < 0.89,
                        "{kind:?} unit {model} t={t} aspect {aspect} cropped {point:?} at {edge}"
                    );
                    assert!(
                        !neighbour.hits(eye - adjacent, point - adjacent, 0.007),
                        "parked sedan hides {kind:?} unit {model} t={t} aspect {aspect} from {eye:?} to {point:?}"
                    );
                }
                let grip = frame.plug.transform_point(charger::grip(model).translation);
                let tail = frame.plug.transform_point(charger::tail(model));
                for target in [grip, tail] {
                    assert!(
                        !panels.hits(body(shot.eye()), body(target), 0.002),
                        "{kind:?} unit {model} t={t} aspect {aspect} blocked from {eye:?} to {:?}",
                        local(target)
                    );
                }
            }
        }
    });
}

#[test]
fn cable_view_only_paces_the_inspected_handoff_and_restores_prior_speed() {
    use super::super::{ACTION_RATE, VisitStep, pace, tests::stuck_visit};
    use crate::live::{
        ViewMode,
        management::{Detail, View},
        traffic::Poses,
    };
    use kilowatt_tycoon::{
        components::VehicleType::Compact, resources::GameClock, states::AppState,
    };

    let mut sample = None;
    every_installation(|_, _, plan| {
        sample.get_or_insert_with(|| {
            [
                plan.sample(plan.lift, false),
                plan.sample(plan.end, false),
                plan.sample(plan.align, true),
            ]
        });
    });
    let [lift, waiting, retrieve] = sample.unwrap();
    let mut app = App::new();
    app.insert_resource(State::new(AppState::Playing))
        .init_resource::<ViewMode>()
        .init_resource::<Handling>()
        .init_resource::<GameClock>()
        .init_resource::<Poses>()
        .init_resource::<Time<Virtual>>()
        .add_systems(Last, pace);
    let world = app.world_mut();
    let unit = world.spawn_empty().id();
    let other = world.spawn_empty().id();
    let person = world.spawn_empty().id();
    world.resource_mut::<Handling>().cables.insert(unit, person);
    let mut visit = stuck_visit(Compact, Some(0), 3, 0., false);
    visit.charger = unit;
    visit.latch.approach_rate = Some(0.33);
    world
        .resource_mut::<Handling>()
        .visits
        .insert(person, visit);
    let stuck = HandlingPose {
        step: VisitStep::Stuck,
        ..waiting
    };
    let normal = 1.5;
    world
        .resource_mut::<Time<Virtual>>()
        .set_relative_speed(normal);
    let slow = normal / ACTION_RATE;
    let cable = View::Cable {
        side: 1.,
        length: 2.,
        moving: true,
    };
    for (frame, selection, expected) in [
        (lift, Some((unit, cable)), slow),
        (waiting, Some((unit, cable)), normal),
        (stuck, Some((unit, cable)), normal * 0.33),
        (stuck, Some((other, cable)), normal),
        (stuck, Some((unit, cable)), normal * 0.33),
        (retrieve, Some((unit, cable)), slow),
        (retrieve, Some((other, cable)), normal),
        (retrieve, Some((unit, View::Meter)), normal),
        (retrieve, Some((unit, cable)), slow),
        (retrieve, None, normal),
    ] {
        app.world_mut()
            .resource_mut::<Handling>()
            .poses
            .insert(person, frame);
        app.world_mut().resource_mut::<ViewMode>().detail = selection.map(|(unit, view)| Detail {
            unit,
            view,
            prior: Orbit::default(),
        });
        app.update();
        let actual = app.world().resource::<Time<Virtual>>().relative_speed();
        assert!((actual - expected).abs() < 1e-5);
    }
}
