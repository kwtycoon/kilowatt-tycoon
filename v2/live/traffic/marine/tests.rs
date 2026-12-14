use super::*;

#[test]
fn stationary_gear_ends_on_the_two_cleats_and_hull_fits_the_slip() {
    let mut triangles = 0;
    for (i, m) in runabout().0.iter().enumerate() {
        assert!(!m.points.is_empty());
        assert_eq!(m.points.len(), m.normals.len());
        assert!(m.triangles.iter().all(|&v| (v as usize) < m.points.len()));
        assert!(
            m.normals
                .iter()
                .all(|&n| Vec3::from_array(n).is_normalized())
        );
        triangles += m.triangles.len() / 3;
        for &v in &m.points {
            let p = Vec3::from_array(v);
            assert!(p.is_finite());
            if i == LINE.0 {
                assert!(
                    p.z < -0.92 || p.z > 3.77,
                    "line crosses boarding or charging area {p:?}"
                );
                continue;
            }
            assert!(
                (BOUNDS.0 - 0.0001..=BOUNDS.1 + 0.0001).contains(&p.z),
                "{p:?} outside hull length"
            );
            assert!(p.x.abs() <= HALF_WIDTH, "{p:?} outside fender clearance");
            if p.x > 0.799 && (p.z - SILL.z).abs() < 0.24 {
                assert!(p.y <= SILL.y + 0.001, "{p:?} blocks boarding step");
            }
        }
        if i == LINE.0 {
            for cleat in fittings::DOCK {
                assert!(
                    m.points
                        .iter()
                        .any(|&v| Vec3::from_array(v).distance(cleat) < 0.01)
                );
            }
        }
    }
    assert!(triangles < 100_000, "runabout has {triangles} triangles");
}

// Find the first visible surface beneath an arbitrary point on the
// actual geometry, including the deck seams and curved contact flanges.
fn hit(faces: &[[Vec3; 3]], p: Vec3, dir: Vec3) -> f32 {
    let mut first = f32::INFINITY;
    for &[a, b, c] in faces {
        let e = b - a;
        let f = c - a;
        let n = dir.cross(f);
        let det = e.dot(n);
        if det.abs() < 1e-10 {
            continue;
        }
        let q = p - a;
        let u = q.dot(n) / det;
        let v = q.cross(e).dot(dir) / det;
        let d = q.cross(e).dot(f) / det;
        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && d >= 0. {
            first = first.min(d);
        }
    }
    first
}

#[test]
fn combo_bores_clear_the_panel_and_controls_have_contact() {
    let mut faces = Vec::new();
    panels(&mut faces);
    let port = inlet();
    let normal = port.rotation * Vec3::Z;
    for (x, y) in [(0., 0.), (0., 0.043), (0.036, -0.064), (-0.036, -0.064)] {
        let origin = port.transform_point(vec3(x, y, 0.12));
        let distance = hit(&faces, origin, -normal) - 0.12;
        assert!((distance - 0.045).abs() < 0.001, "panel at {distance} m");
    }
    // The surrounding shoulder must meet the outside of the closed
    // painted cover. Probe the four edges, not the centre recess.
    for (x, y) in [(0., 0.096), (0., -0.142), (0.099, -0.025), (-0.099, -0.025)] {
        let face = port.transform_point(vec3(x, y, 0.017));
        let offset = hit(&faces, face + normal * 0.06, -normal) - 0.06;
        assert!(
            offset.abs() < 0.0015,
            "hatch proud of the hull by {offset} m at {x} {y}"
        );
    }
    let seat = driver_seat();
    let top = seat.hip + Vec3::Y * 0.15;
    assert!((hit(&faces, top, Vec3::NEG_Y) - 0.15).abs() < 0.005);
    for hand in seat.grips {
        assert!((hit(&faces, hand + Vec3::Z * 0.08, Vec3::NEG_Z) - 0.062).abs() < 0.005);
    }
    for p in [SILL, seat.foot[0], seat.foot[1]] {
        assert!(
            (hit(&faces, p + Vec3::Y * 0.1, Vec3::NEG_Y) - 0.1).abs() < 0.007,
            "{p:?} does not meet deck"
        );
    }
}
