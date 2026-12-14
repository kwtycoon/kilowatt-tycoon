use super::*;
use kilowatt_tycoon::components::VehicleType::{self, *};
use std::f32::consts::PI;

const FLEET: &[(VehicleType, Option<u32>)] = &[
    (Compact, Some(0)),
    (Sedan, Some(1)),
    (Sedan, Some(4)),
    (Crossover, Some(3)),
    (Crossover, Some(4)),
    (Suv, Some(2)),
    (Suv, Some(5)),
    (Bus, None),
    (Semi, None),
    (Tractor, None),
    (Firetruck, None),
    (Pickup, None),
    (Motorcycle, None),
    (Scooter, None),
    (CamperVan, None),
    (Speedboat, None),
];

pub(in crate::live) fn plan_for(
    kind: VehicleType,
    variant: Option<u32>,
    model: usize,
    angle: f32,
    reversed: bool,
) -> Plan {
    let base = Transform::from_xyz(-14., 0.055, 12.).with_rotation(Quat::from_rotation_y(angle));
    let pull_in = traffic::fit(kind, variant).pull_in(reversed);
    let body = Transform::from_translation(base.transform_point(vec3(0., -0.055, 4. - pull_in)))
        .with_rotation(
            base.rotation
                * Quat::from_rotation_y(if kind == CamperVan {
                    -PI * 0.5
                } else if reversed {
                    PI
                } else {
                    0.
                }),
        )
        .with_scale(Vec3::splat(if variant.is_some() {
            traffic::CAR_SCALE
        } else {
            1.
        }));
    Plan::new(body, kind, variant, model, base, None)
}

pub(super) fn every_installation(mut inspect: impl FnMut(VehicleType, Option<u32>, &Plan)) {
    for &(kind, v) in FLEET {
        for model in 1..=5 {
            if matches!(kind, Motorcycle | Scooter) && model != 1 {
                continue;
            }
            for angle in [0., PI] {
                for reverse in [false, true] {
                    if reverse && kind.footprint_length_tiles() > 1 {
                        continue;
                    }
                    inspect(kind, v, &plan_for(kind, v, model, angle, reverse));
                }
            }
        }
    }
}

fn same(a: Transform, b: Transform) {
    assert!(
        a.translation.distance(b.translation) < 0.00005,
        "{:?} != {:?}",
        a.translation,
        b.translation
    );
    assert!(a.rotation.dot(b.rotation).abs() > 0.99999);
}

#[test]
fn every_inlet_meets_the_nose_along_its_own_axis_in_both_rows() {
    every_installation(|kind, variant, p| {
        let socket = p.body.mul_transform(traffic::access::inlet(kind, variant));
        let tip = charger::seated(socket);
        let rest = p.sample(p.end, false);
        same(tip, rest.plug);
        let dock = p.base.mul_transform(charger::holster(p.model, rest.side));
        for returning in [false, true] {
            let board = p.sample(p.exit * 0.5, returning);
            assert_eq!(
                board.door,
                if matches!(kind, Motorcycle | Scooter | Speedboat) {
                    0.
                } else {
                    1.
                }
            );
            same(board.plug, dock);
            assert_eq!(board.lid, 0.);
            assert_eq!(p.sample(p.seat, returning).latch, 0.);
            let grip = p.sample((p.lift + p.take) * 0.5, returning);
            let insert = p.sample((p.align + p.seat) * 0.5, returning);
            for (pose, seat) in [(grip, dock), (insert, tip)] {
                let offset = seat.rotation.inverse() * (pose.plug.translation - seat.translation);
                assert!(offset.xy().length() < 0.00001 && (0.053..0.105).contains(&offset.z));
                assert_eq!(pose.latch, 1.);
                assert_eq!(pose.door, 0.);
                assert_eq!(pose.action.reach, 1.);
                same(
                    pose.plug.mul_transform(charger::grip(p.model)),
                    pose.action.grip.unwrap(),
                );
                assert_eq!(pose.action.support.is_some(), p.model != 1);
            }
            let moving = p.sample(p.cover + 0.79, returning);
            assert!(moving.lid > 0. && moving.lid < 1.);
            let (finger, weight) = moving.action.hatch.unwrap();
            let pull = traffic::access::hatch(p.socket, moving.lid, kind);
            assert!(finger.distance(pull) < 0.0001 && weight == 1.);
            assert_eq!(moving.action.assist, 0.);
            assert_eq!(insert.lid, 1.);
            same(p.sample(p.seat, returning).plug, tip);
        }
    });
}

#[test]
fn moored_inlet_tracks_the_boat_and_keeps_the_soles_on_the_pier() {
    for model in 1..=5 {
        let p = plan_for(Speedboat, None, model, PI, false);
        let tail = p
            .sample(p.seat, false)
            .plug
            .transform_point(charger::tail(model));
        let rating = [0., 11., 50., 150., 350., 100.][model];
        let measured = kilowatt_tycoon::resources::marina::boot(model != 1, rating);
        assert!(p.body.transform_point(measured).distance(tail) < 0.00002);
        for returning in [false, true] {
            for (idx, t) in [p.lift, p.cover + 0.61, p.align, p.seat, p.end]
                .into_iter()
                .enumerate()
            {
                let mut f = p.sample(t, returning);
                let before = f;
                let mut hull = p.body;
                hull.translation.y += (idx as f32 - 2.) * 0.011;
                hull.rotation *= Quat::from_rotation_z(-0.003) * Quat::from_rotation_x(0.004);
                p.follow_hull(&mut f, hull, t);
                let socket = hull.mul_transform(traffic::access::inlet(Speedboat, None));
                assert_eq!(f.body, hull);
                assert_eq!(f.root, before.root);
                if t == p.lift {
                    same(f.plug, before.plug);
                } else if t >= p.seat {
                    same(f.plug, charger::seated(socket));
                }
                if let Some(grip) = f.action.grip {
                    same(grip, f.plug.mul_transform(charger::grip(model)));
                }
                if let Some(brace) = f.action.support {
                    same(brace, f.plug.mul_transform(charger::brace(model)));
                }
                if let Some((finger, _)) = f.action.hatch {
                    assert!(
                        finger.distance(traffic::access::hatch(socket, f.lid, Speedboat)) < 0.00005
                    );
                }
            }
        }
    }
}

#[test]
fn continuous_travel_holds_the_lead_in_front_and_clears_guards_and_bumpers() {
    const DT: f32 = 1. / 60.;
    every_installation(|kind, v, p| {
        for returning in [false, true] {
            let mut last = p.sample(0., returning);
            let mut t = 0.;
            while t < p.end {
                t += DT;
                let frame = p.sample(t, returning);
                let root = frame.root;
                let plug = frame.plug;
                let station = p.base.rotation.inverse() * (root.translation - p.base.translation);
                let fail = || {
                    format!(
                        "{kind:?}/{v:?} unit {} at {t:.3}, reverse={returning}, {:?} at {station:?}",
                        p.model, frame.step
                    )
                };
                assert!(
                    root.translation.distance(last.root.translation) < 1.55 * DT,
                    "root jump {}",
                    fail()
                );
                assert!(
                    root.rotation.angle_between(last.root.rotation) < 10.5 * DT,
                    "spin {}",
                    fail()
                );
                assert!(
                    plug.translation.distance(last.plug.translation) < 5. * DT,
                    "lead jump {} last={:?} current={:?} cover={:.3} take={:.3} {}",
                    plug.translation.distance(last.plug.translation),
                    last.plug,
                    plug,
                    p.cover,
                    p.take,
                    fail()
                );
                assert!(
                    plug.rotation.angle_between(last.plug.rotation) < 13. * DT,
                    "lead flip {}",
                    fail()
                );
                assert!((-0.0001..0.056).contains(&root.translation.y));
                assert!(
                    station.x.abs() < 1.81 && station.z > 0.11,
                    "out of bay {}",
                    fail()
                );
                if kind == Speedboat && station.z > 2. {
                    // The starboard finger is 1.27–3.11 m from the slip axis.
                    assert!(
                        (1.40..2.98).contains(&station.x),
                        "visitor stepped off dock {}",
                        fail()
                    );
                }
                for side in [-1., 1.] {
                    let post = vec2(side * 1.24, -0.076);
                    assert!(station.xz().distance(post) > 0.36, "guard {}", fail());
                }
                if matches!(
                    frame.step,
                    VisitStep::Approach
                        | VisitStep::BackToDoor
                        | VisitStep::Carry
                        | VisitStep::ReturnLead
                ) {
                    let here = p.body.rotation.inverse() * (root.translation - p.body.translation);
                    let (a, b, w) = frame.bounds;
                    if (a - 0.12..b + 0.12).contains(&here.z) {
                        assert!(here.x.abs() > w * 0.5 + 0.07, "body {}", fail());
                    }
                    if matches!(frame.step, VisitStep::Carry | VisitStep::ReturnLead) {
                        let grip = frame.action.grip.unwrap();
                        let hold = root.rotation.inverse() * (grip.translation - root.translation);
                        assert!(
                            hold.z > 0.209 && hold.length() < 1.39,
                            "grip {hold:?} {}",
                            fail()
                        );
                        same(plug.mul_transform(charger::grip(p.model)), grip);
                    }
                }
                last = frame;
            }
        }
    });
}

#[test]
fn paused_short_and_interrupted_visits_cannot_release_a_vehicle_with_an_open_door() {
    let fixture = || Visit {
        charger: Entity::PLACEHOLDER,
        plan: plan_for(Bus, None, 4, PI, false),
        cursor: 0.,
        powered: false,
        turn: None,
        interrupted: false,
        seen: false,
    };
    for interrupted in [false, true] {
        let mut v = fixture();
        let mut phase = PlugPhase::Fitting;
        let elapsed = if interrupted {
            v.plan.cover + 0.79
        } else {
            v.plan.seat - 0.01
        };
        assert!(!v.advance(&mut phase, elapsed, false));
        let before = v.plan.sample(v.cursor, false);
        for _ in 0..10 {
            assert!(!v.advance(&mut phase, 0., false));
            same(before.plug, v.plan.sample(v.cursor, false).plug);
            assert_eq!(phase, PlugPhase::Fitting);
        }
        if !interrupted {
            assert!(!v.advance(&mut phase, 0.025, false));
            assert_eq!(phase, PlugPhase::Seated);
            assert!(!v.advance(&mut phase, 1.6, true));
            assert_eq!(v.cursor, v.plan.end);
        }
        assert!(!v.advance(&mut phase, 0.06, true));
        assert_eq!(phase, PlugPhase::Returning);
        let mut ticks = 0;
        while !v.advance(&mut phase, 0.08, true) {
            ticks += 1;
            assert!(ticks < 360 && v.cursor > 0.);
        }
        let ready = v.plan.sample(v.cursor, true);
        assert_eq!((ready.board, ready.lid, ready.door), (Some(0.), 0., 0.));
        same(
            ready.plug,
            v.plan
                .base
                .mul_transform(charger::holster(v.plan.model, ready.side)),
        );
    }
}

#[test]
fn worn_leads_bind_before_release_with_the_footing_and_keyed_axis_unchanged() {
    every_installation(|kind, variant, p| {
        let mut worn = Plan::new(p.body, kind, variant, p.model, p.base, None);
        worn.set_condition(1.);
        assert!((worn.seat - p.seat - 0.34).abs() < 0.00001);
        let nose = charger::seated(worn.socket);
        let draw = |t| {
            let frame = worn.sample(t, true);
            let gap = nose.rotation.inverse() * (frame.plug.translation - nose.translation);
            assert!(gap.xy().length() < 0.0001);
            assert!(frame.plug.rotation.dot(nose.rotation).abs() > 0.99999);
            same(
                frame.plug.mul_transform(charger::grip(p.model)),
                frame.action.grip.unwrap(),
            );
            (gap.z, frame)
        };
        let (pull, first) = draw(worn.seat - 0.176);
        let (recoil, second) = draw(worn.seat - 0.274);
        same(first.root, second.root);
        assert!(pull > 0.002 && recoil < 0.0001 && first.action.effort > 0.99);
        assert!(!worn.pins_clear(worn.seat - 0.274));
        let mut clear = false;
        for tick in 0..=90 {
            let t = worn.seat - tick as f32 * 0.01;
            let gap = draw(t).0;
            assert!((-1e-5..0.178).contains(&gap));
            assert!(!clear || worn.pins_clear(t));
            assert_eq!(
                worn.pins_clear(t),
                charger::used_pins(worn.model).all(|i| gap >= charger::pin_reach(i))
            );
            clear = worn.pins_clear(t);
        }
        assert!(clear);
    });
}

#[test]
fn a_reprojected_visit_keeps_the_same_lead_and_release_attempt() {
    for &(kind, variant) in FLEET {
        let model = if matches!(kind, Motorcycle | Scooter) {
            1
        } else {
            3
        };
        let mut old = plan_for(kind, variant, model, 0., false);
        old.set_condition(0.77);
        let mut end = old.end;
        old.catch_latch(&mut end);
        let lead = usize::from(old.side < 0.);
        let mut body = old.body;
        body.translation += vec3(0.02, 0., 0.152);
        let mut new = Plan::new(body, kind, variant, model, old.base, Some(lead));
        for cursor in [
            old.exit * 0.5,
            old.lift - 0.05,
            old.take - 0.21,
            old.cover - 0.1,
            old.seat - 1.43,
            old.seat - 0.83,
            old.seat - 0.2,
            end,
        ] {
            let t = new.resume(&old, cursor);
            let (a, b) = (old.sample(cursor, true), new.sample(t, true));
            assert_eq!((a.step, a.side), (b.step, b.side));
            assert_eq!(old.pins_clear(cursor), new.pins_clear(t));
            assert!((a.action.effort - b.action.effort).abs() < 0.0001);
            if cursor >= old.align {
                assert!(
                    (a.plug.translation.distance(old.socket.translation)
                        - b.plug.translation.distance(new.socket.translation))
                    .abs()
                        < 0.00001
                );
            }
        }
    }
}

#[test]
fn interrupted_walks_pivot_without_teleporting_the_load_or_releasing_the_bay() {
    for &(kind, variant) in FLEET {
        let model = if matches!(kind, Motorcycle | Scooter) {
            1
        } else {
            3
        };
        for holding in [false, true] {
            for gap in [0.2, 0.39, 0.55, 0.88, 1.18, 1.47] {
                let plan = plan_for(kind, variant, model, PI, false);
                let cursor = if holding { plan.take } else { plan.exit } + gap;
                let mut visit = Visit {
                    charger: Entity::PLACEHOLDER,
                    plan,
                    cursor,
                    powered: false,
                    interrupted: false,
                    seen: false,
                    turn: None,
                };
                let mut phase = PlugPhase::Fitting;
                let start = visit.frame(false);
                assert!(!visit.advance(&mut phase, 0.01, true));
                assert_eq!(phase, PlugPhase::Returning);
                let mut last = visit.frame(true);
                same(start.root, last.root);
                same(start.plug, last.plug);
                let mut steps = 0;
                while visit.turn.is_some() {
                    assert!(steps < 64);
                    assert!(!visit.advance(&mut phase, 0., true));
                    same(visit.frame(true).plug, last.plug);
                    same(visit.frame(true).root, last.root);
                    assert!(!visit.advance(&mut phase, 1. / 60., true));
                    let now = visit.frame(true);
                    assert!(now.root.rotation.angle_between(last.root.rotation) < 0.18);
                    assert!(now.plug.translation.distance(last.plug.translation) < 0.098);
                    assert!(now.plug.rotation.angle_between(last.plug.rotation) < 0.23);
                    if holding {
                        let grip = now.action.grip.unwrap();
                        same(grip, now.plug.mul_transform(charger::grip(model)));
                        let relative =
                            now.root.rotation.inverse() * (grip.translation - now.root.translation);
                        assert!(relative.z > 0.21);
                        if let Some(assist) = now.action.support {
                            same(assist, now.plug.mul_transform(charger::brace(model)));
                        }
                    }
                    last = now;
                    steps += 1;
                }
                assert!(steps > 10);
                assert!(visit.cursor <= cursor);
                let end = visit.plan.sample(visit.cursor, true);
                same(end.plug, last.plug);
                same(end.root, last.root);
            }
        }
    }
}

#[test]
fn aborting_a_partial_insertion_cannot_pull_the_pin_further_in() {
    for i in 1..95 {
        let mut plan = plan_for(Sedan, Some(1), 3, PI, false);
        plan.set_condition(1.);
        let cursor = plan.align + i as f32 * 0.01;
        let mut visit = Visit {
            charger: Entity::PLACEHOLDER,
            plan,
            cursor,
            powered: false,
            interrupted: false,
            seen: false,
            turn: None,
        };
        let mut phase = PlugPhase::Fitting;
        let start = visit.frame(false);
        assert!(!visit.advance(&mut phase, 0.01, true));
        same(visit.frame(true).plug, start.plug);
        let depth = |f: HandlingPose| f.plug.translation.distance(start.plug.translation);
        let mut last = 0.;
        while visit.cursor > visit.plan.align + 0.01 {
            assert!(!visit.advance(&mut phase, 0.01, true));
            let now = depth(visit.frame(true));
            assert!(now >= last - 0.00001);
            last = now;
        }
    }
}

/// Exercise the same eased orbit as the renderer, forward and backward.
/// Check the entire sight line through the turn at the bumper.
#[test]
fn follow_keeps_the_cab_out_of_the_walk_to_and_from_the_dispenser() {
    every_installation(|kind, v, p| {
        let height = match kind {
            Motorcycle | Scooter => return,
            Bus | Semi | Firetruck | Tractor => 3.1,
            Pickup => 1.85,
            _ => 1.5,
        };
        let (start, end, width) = traffic::bounds(kind);
        let to_body = p.body.compute_affine().inverse();
        for (returning, dt) in [
            (false, 1_f32 / 60.),
            (true, -1. / 60.),
            (false, 1. / 30.),
            (true, -1. / 30.),
        ] {
            let mut t = if returning { p.cover } else { p.exit };
            let mut lens = p.camera(&p.sample(t, returning), t, 1.);
            while (p.exit..=p.cover).contains(&t) {
                let pose = p.sample(t, returning);
                lens.approach(p.camera(&pose, t, 1.), dt.abs());
                let eye = lens.eye();
                for step in 0..=12 {
                    let point = to_body.transform_point3(eye.lerp(lens.focus, step as f32 / 13.));
                    // The narrow tractor hood carries its inlet above the
                    // front tyres, well inside their outer track.
                    let half = if kind == Tractor && point.y > 0.96 && point.z < 0.19 {
                        0.68
                    } else {
                        width * 0.5
                    };
                    assert!(
                        point.y >= height
                            || point.x.abs() >= half + 0.04
                            || !(start - 0.04..end + 0.04).contains(&point.z),
                        "{kind:?}/{v:?} unit {} at {t:.3}, dt={dt} {:?}, obstruction {point:?}",
                        p.model,
                        pose.step
                    );
                }
                t += dt;
            }
        }
    });
}

mod cable;
