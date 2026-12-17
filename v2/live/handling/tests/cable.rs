//! Sweep the centreline that the renderer actually extrudes, including
//! the Hermite samples between physics nodes. The plug and every collision
//! query use real metres, independent of the passenger mesh's import scale.
use super::*;
use crate::live::{
    bay,
    equipment::lead::{Cable, Deployment, Suspension},
};

fn target(p: &Plan, f: HandlingPose) -> Deployment {
    Deployment {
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
    .local(p.base, p.model)
}

fn points(line: &[Vec3], mut visit: impl FnMut(Vec3)) {
    for edge in line.windows(2) {
        let count = (edge[0].distance(edge[1]) / 0.018).ceil().max(1.) as usize;
        for n in 0..count {
            visit(edge[0].lerp(edge[1], n as f32 / count as f32));
        }
    }
    visit(*line.last().unwrap());
}

#[test]
fn deployed_leads_clear_the_ground_and_vehicle_at_render_resolution() {
    sweep(12.);
}

#[test]
#[ignore = "longer sweep of the complete installation matrix at video and gameplay rates"]
fn deployed_leads_clear_at_higher_frame_rates() {
    sweep(30.);
    sweep(60.);
}

fn sweep(fps: f32) {
    let mut peak = 0_f32;
    let mut fastest = String::new();
    let mut cases = 0;
    let mut panels = None;
    let mut key = None;
    every_installation(|kind, v, p| {
        if key != Some((kind, v)) {
            panels = Some(traffic::geometry::Panels::new(kind, v));
            key = Some((kind, v));
        }
        let reference = panels.as_ref().unwrap();
        let mut line = None;
        let mut previous = None;
        let mut frames = 0;
        let reverse = (p.body.rotation * Vec3::Z).dot(p.base.rotation * Vec3::Z) < 0.;
        let r = charger::radius(p.model);
        let shape = charger::size(p.model);
        let mut sample = |t, returning, dt: f32| {
            let mut frame = p.sample(t, returning);
            if kind == Speedboat {
                // Exercise the full sheltered travel envelope through the
                // outward and return strokes, including the two ferrules.
                let phase = frames as f32 * dt * 3.9;
                let mut hull = p.body;
                hull.translation.y += 0.105 * phase.sin();
                hull.rotation *= Quat::from_rotation_x(0.015 * phase.cos())
                    * Quat::from_rotation_z(0.015 * (phase * 0.83).sin());
                p.follow_hull(&mut frame, hull, t);
            }
            let deploy = target(p, frame);
            let pin=Suspension::for_vehicle(kind).pin(p.model,p.side);
            let chain = line.get_or_insert_with(|| Cable::suspended(p.model, deploy,pin));
            chain.advance(deploy, dt);
            let current = charger::wire_path(p.model, &chain.points);
            let (body, _) = deploy.vehicle.unwrap();
            let describe = |q: Vec3| {
                format!(
                    "{kind:?}/{v:?} model={} backing={reverse} return={returning} {t:.2} {:?} at {q:.3?}",
                    p.model, frame.step
                )
            };
            if let Some(before) = previous {
                for (knot, (&q, b)) in chain.points.iter().zip(before).enumerate() {
                    let speed = q.distance(b) / dt;
                    if speed > peak {
                        peak = speed;
                        fastest = format!("{} from {b:.3?} node {knot}", describe(q));
                    }
                }
            }
            previous = Some(chain.points);
            let (first, last) = (current[0], *current.last().unwrap());
            assert!(last.distance(deploy.plug.transform_point(charger::tail(p.model))) < 0.0001);
            assert!(first.distance(charger::outlet(p.model) * vec3(p.side, 1., 1.)) < 0.0001);
            let post = |q: Vec3| {
                let base = if q.y < 0.075 { 0.17 } else { 0.092 };
                let axis = vec2(bay::POST.x.copysign(q.x), bay::POST.y);
                (q.xz().distance(axis) - base).max(q.y - 1.062)
            };
            points(&current, |q| {
                assert!(q.is_finite());
                let floor = q.y + bay::DECK - bay::floor(q.xz());
                let wall = (q.x.abs() - 0.5 * shape.width).max(q.z.abs() - 0.5 * shape.depth);
                for (feature, clearance) in [
                    ("deck or stop", floor),
                    ("bollard", post(q)),
                    ("cabinet", wall),
                ] {
                    assert!(
                        clearance + 0.0005 >= r,
                        "{} clips {feature} by {:.4} m",
                        describe(q),
                        r - clearance
                    );
                }
            });
            // A truck's recessed inlet can sit inside its wheel envelope.
            // Test the rendered panels, not an axis-aligned proxy box.
            let to_panel = |q| body.rotation.inverse() * (q - body.translation);
            for (index, w) in current.windows(2).enumerate() {
                let (a, b) = (to_panel(w[0]), to_panel(w[1]));
                let radius = if p.model != 1 && index.abs_diff(2 * charger::SUPPORT) < 2 {
                    r + 0.015
                } else {
                    r
                };
                assert!(
                    !reference.hits(a, b, radius),
                    "Vehicle contact at {} interval {index} with {a:.3?} to {b:.3?}",
                    describe(w[0])
                );
            }
            if p.model != 1 {
                let tether = [
                    pin,
                    chain.points[charger::SUPPORT],
                ];
                points(&tether, |q| {
                    let wall = (q.x.abs() - shape.width * 0.5).max(q.z.abs() - shape.depth * 0.5);
                    assert!(
                        wall + 0.0005 >= 0.007,
                        "Retractor hits housing at {}",
                        describe(q)
                    );
                });
            }
            frames += 1;
        };
        let dt = 1. / fps;
        let n = ((p.end - p.lift) / dt).ceil() as usize;
        for i in 0..=n {
            sample((p.lift + i as f32 * dt).min(p.end), false, dt);
        }
        for _ in 0..8 {
            sample(p.end, false, dt);
        }
        for i in 0..=n {
            sample((p.end - i as f32 * dt).max(p.lift), true, dt);
        }
        cases += frames;
    });
    println!("Tested {cases} physical poses at {fps} Hz. Peak node speed {peak:.2} m/s {fastest}");
    assert!(cases > 40_000);
    assert!(peak < 8., "Free cable snapped at {peak:.2} m/s, {fastest}");
}
