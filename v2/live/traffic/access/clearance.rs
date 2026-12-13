//! Collision surfaces for connector and lead tests. Everything here is
//! evaluated offline against the same assets used by the parked vehicles.
use super::super::{CAR_SCALE, bikes, special};
use super::*;

/// Vehicle-local physical metres, -Z forward. Apply position and rotation
/// only. Includes wheels at zero steer, doors closed, deployed bike stands
/// and the scooter delivery box. Excludes the socket and its hinged lid.
pub(in crate::live) fn panels(kind: VehicleType, variant: Option<u32>) -> Vec<[Vec3; 3]> {
    let mut out = Vec::new();
    let car = matches!(kind, Compact | Sedan | Crossover | Suv)
        .then(|| variant.unwrap_or_else(|| default_variant(kind)));
    special::check_panels(kind, car, &mut out);
    if let Some(v) = car {
        let (i, s) = vehicle::assembly(v);
        let file = [
            "electric-fastback",
            "hot-hatchback",
            "luxury-suv",
            "sport-sedan",
        ][i];
        for node in ["Body", "Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR"] {
            let start = out.len();
            let origin = vehicle::tests::inspect_mesh(file, node, |material, points, ids| {
                if material == "Exhaust" {
                    return;
                }
                let point = |k: usize| {
                    let mut p = points[k];
                    match material {
                        "Plate" | "Plate_Back" => p.x *= 0.743,
                        "Under" | "Arch" | "Chassis" => {
                            if material == "Under" {
                                let mut src = (-p).with_y(p.y).to_array();
                                vehicle::undertray(i, &mut src);
                                p.x = -src[0];
                            }
                            if i == 3 {
                                p.y = vehicle::splitter(p.y);
                            }
                        }
                        _ => {}
                    }
                    p
                };
                for (face, tri) in ids.as_chunks::<3>().0.iter().enumerate() {
                    if material != "Gap" || !vehicle::filler_outline(i, face) {
                        out.push(tri.map(point));
                    }
                }
            });
            let flip = if node.ends_with('R') {
                vec3(-1., 1., -1.)
            } else {
                Vec3::ONE
            };
            for p in out[start..].iter_mut().flatten() {
                *p = (*p * flip + origin) * (s * CAR_SCALE);
            }
        }
    } else if matches!(kind, Motorcycle | Scooter) {
        let moto = kind == Motorcycle;
        let (file, rake) = if moto {
            ("street-motorcycle", 0.4276057)
        } else {
            ("scooter", 0.462512)
        };
        // The source's front wheel cancels its parent fork's rake.
        // inspect_mesh converts the source positions to traffic axes.
        let mut group = |node: &str, parent: Transform, rotation: Quat| {
            let first = out.len();
            let offset = vehicle::tests::inspect_mesh(file, node, |material, points, ids| {
                if matches!(material, "Exhaust" | "Steel_Brushed")
                    || (!moto && node == "Swingarm" && material == "Alloy_Black")
                {
                    return;
                }
                let omitted = bikes::exhaust_faces(moto, node, material);
                for (face, tri) in ids.as_chunks::<3>().0.iter().enumerate() {
                    if omitted.as_ref().is_none_or(|r| !r.contains(&face)) {
                        out.push(tri.map(|i| points[i]));
                    }
                }
            });
            let pose =
                Transform::from_translation(parent.transform_point(offset)).with_rotation(rotation);
            for p in out[first..].iter_mut().flatten() {
                *p = pose.transform_point(*p);
            }
            pose
        };
        let body = group("Body", Transform::IDENTITY, Quat::IDENTITY);
        let swing = group("Swingarm", body, Quat::IDENTITY);
        group("Wheel_Rear", swing, Quat::IDENTITY);
        let fork = group("Fork", body, Quat::from_rotation_x(rake));
        group("Wheel_Front", fork, Quat::IDENTITY);
        group("Side_Stand", body, bikes::stand_rotation(kind, 1.));
    }
    out
}

/// Outside depth relative to the mating face, negative into the vehicle.
/// Shooting through full triangles also picks up small panels and arches
/// whose vertices are all outside the socket footprint.
fn surface(faces: &[[Vec3; 3]], at: Vec2) -> f32 {
    let mut top = f32::NEG_INFINITY;
    for &[a, b, c] in faces {
        let (e, f) = (b - a, c - a);
        let det = e.xy().perp_dot(f.xy());
        if det.abs() < 1e-10 {
            continue;
        }
        let q = at - a.xy();
        let (u, v) = (q.perp_dot(f.xy()) / det, e.xy().perp_dot(q) / det);
        if u >= -0.00001 && v >= -0.00001 && u + v <= 1.00001 {
            top = top.max(a.z + e.z * u + f.z * v);
        }
    }
    top
}

#[test]
fn parked_inlets_clear_the_wheels_and_have_full_flange_support() {
    use crate::live::charger;
    for (kind, variant) in [
        (Compact, Some(0)),
        (Sedan, Some(1)),
        (Suv, Some(2)),
        (Crossover, Some(3)),
        (Pickup, None),
        (Bus, None),
        (Semi, None),
        (Firetruck, None),
        (Tractor, None),
        (Scooter, None),
        (Motorcycle, None),
        (Snowmobile, None),
        (Speedboat, None),
    ] {
        let mut socket = inlet(kind, variant);
        if variant.is_some() {
            socket.translation *= CAR_SCALE;
        }
        let bike = !combo_inlet(kind);
        let frame = Cover::new(bike);
        let half = vec2(frame.width, frame.height) * 0.5;
        let faces: Vec<_> = panels(kind, variant)
            .into_iter()
            .map(|tri| tri.map(|p| socket.rotation.inverse() * (p - socket.translation)))
            .filter(|tri| {
                let [a, b, c] = *tri;
                let low = a.min(b).min(c);
                let high = a.max(b).max(c);
                low.x <= half.x
                    && high.x >= -half.x
                    && low.y <= 0.276
                    && high.y >= -0.34
                    && high.z >= -0.1
            })
            .collect();
        // Check the full rounded footprint of the deep rubber carrier
        // every 4 mm. Five centre rays miss the unsupported lower corner
        // over the SUV's wheel well and the top edge on the bike fairing.
        for u in -19..=19 {
            for v in -24..=24 {
                let p = vec2(u as f32, v as f32) * 0.004;
                let arc = (p.abs() - half + Vec2::splat(0.035)).max(Vec2::ZERO);
                if arc.length() > 0.031 {
                    continue;
                }
                let q = p + Vec2::Y * frame.y;
                let d = surface(&faces, q);
                assert!(
                    (-0.0935..-0.001).contains(&d),
                    "{kind:?} unsupported flange at {q:?}: {d}"
                );
                if q.length() < 0.039 || (!bike && q.x.abs() < 0.039 && (q.y + 0.068).abs() < 0.021)
                {
                    assert!(d < -0.025, "{kind:?} body enters bore at {q:?}: {d}");
                }
            }
        }
        // The fully seated pose is the deepest point of a straight
        // extraction. Measure the handle and relief through to the cable.
        for model in 1..=if bike { 1 } else { 5 } {
            let plug = charger::seated(Transform::IDENTITY);
            let a = plug.transform_point(charger::grip(model).translation);
            let b = plug.transform_point(charger::tail(model));
            for n in 0..=20 {
                let p = a.lerp(b, n as f32 / 20.);
                for s in [-1., 0., 1.] {
                    let panel = surface(&faces, p.xy() + Vec2::X * (s * 0.03));
                    assert!(
                        panel < p.z - 0.034,
                        "{kind:?}, model {model} boot at {p:?}, panel {panel}"
                    );
                }
            }
        }
        // Sweep the free edge through the lid's full stroke, including
        // the fully open position above the barrel.
        let hinge = Motion::Cover(Transform::IDENTITY, frame.pin());
        for n in 0..=32 {
            let lid = hinge.pose(n as f32 / 32.);
            for x in [-0.034, 0., 0.034] {
                let p = lid.transform_point(vec3(x, frame.y - half.y + 0.003, 0.003));
                assert!(
                    surface(&faces, p.xy()) < p.z,
                    "{kind:?} blocked lid at {p:?}"
                );
            }
        }
    }
}
