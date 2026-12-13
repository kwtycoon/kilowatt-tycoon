//! Split the original stampings and glass at the actual cab seams. The same
//! membranes continue through several panels, so classifying whole triangles
//! would leave glass across the threshold. Cut only once, at library creation.
use super::{cab::*, *};

pub(super) fn open_cab(body: &mut Kit, kind: VehicleType) -> Kit {
    use Vec4 as V;
    let mut door = Kit::default();
    let (side, x, bottom, top, front, rear) = match kind {
        Pickup => (-1., 0.659, 0.493, 1.496, -0.808, -0.113),
        Tractor => (-1., 0.59, 0.907, 2.067, 0.046, 0.799),
        Bus => (1., 0.729, 0.437, 2.354, 0.465, 1.377),
        Semi => (-1., 0.823, 0.968, 2.468, -1.479, -0.156),
        Firetruck => (-1., 0.823, 0.968, 2.248, -1.479, -0.156),
        _ => return door,
    };
    let mut planes = vec![
        V::new(side, 0., 0., -x),
        V::new(0., 1., 0., -bottom),
        V::new(0., -1., 0., top),
        V::new(0., 0., 1., -front),
        V::new(0., 0., -1., rear),
    ];
    if kind == Pickup {
        // The leading edge follows the raked A pillar.
        planes.push(V::new(0., -1.04, 1., 1.808));
    } else if kind == Tractor {
        // A tangent to the outside of the drive-wheel fender. Keep the
        // entire wheel arch fixed while the tapered glass door opens.
        planes.push(V::new(0., 1., -1.49, -0.649));
    }
    body.partition(&mut door, &planes);
    let contacts = super::super::access::door(kind, None);
    if kind == Bus {
        // The sliding entrance lays against the outside of the bus. Only
        // the entrance frame moves, not the cut-away paint behind it.
        door = boarding_panel();
        for z in [front - 0.018, rear + 0.018] {
            body.side(
                SEAL,
                vec3(1.049, 1.397, z),
                vec3(0.151, 1.918, 0.039),
                0.012,
            );
        }
        body.panel(
            INK,
            vec3(0.951, 0.399, 0.921),
            vec3(0.412, 0.069, 0.959),
            0.026,
        );
        body.panel(
            GOLD,
            vec3(1.113, 0.438, 0.921),
            vec3(0.077, 0.012, 0.921),
            0.004,
        );
        body.panel(
            VINYL,
            vec3(0.028, 0.693, 0.333),
            vec3(1.753, 0.13, 2.283),
            0.03,
        );
        body.panel(
            GOLD,
            vec3(0.917, 0.754, 0.921),
            vec3(0.042, 0.01, 0.864),
            0.004,
        );
        body.tube(
            GOLD,
            contacts.grab - Vec3::Y * 0.629,
            contacts.grab + Vec3::Y * 0.605,
            0.021,
        );
    } else {
        let (inner, base, belt, crown) = match kind {
            Pickup => (0.824, 0.497, 1.022, 0.735),
            Tractor => (0.652, 0.938, 1.053, 0.694),
            _ => (1.006, 0.976, 1.407, 1.005),
        };
        let mid_z = (front + rear) * 0.5;
        let width = rear - front;
        let trim = if kind == Tractor { rear - 0.176 } else { 0. };
        door.side(
            VINYL,
            vec3(-inner, (base + belt) * 0.5, mid_z - trim * 0.5),
            vec3(0.045, belt - base, width - trim),
            0.026,
        );
        if kind != Tractor {
            door.side(
                SEAL,
                vec3(-inner + 0.031, belt - 0.161, mid_z),
                vec3(0.076, 0.078, width * 0.656),
                0.029,
            );
            door.side(
                SATIN,
                vec3(-inner + 0.076, belt - 0.136, mid_z + width * 0.147),
                vec3(0.023, 0.033, width * 0.224),
                0.012,
            );
            door.side(
                RED,
                vec3(-inner + 0.029, base + 0.074, rear - 0.095),
                vec3(0.018, 0.046, 0.127),
                0.016,
            );
        }
        let angled = if kind == Pickup { 0.225 } else { 0. };
        let leading = vec3(-crown, top, front + angled);
        let trailing = vec3(-crown, top, rear);
        let rear_end = if kind == Tractor {
            for s in SIDES {
                let axis = vec2(0.681, 0.971);
                body.arc(LIVERY, 0.898 * s, axis, 0.745, 0.456, 0.087);
                body.arc((3, 0x346731), 1.102 * s, axis, 0.741, 0.051, 0.059);
            }
            let g = contacts.grab;
            body.line(
                SATIN,
                &[
                    g + vec3(0.131, -0.076, -0.033),
                    g - vec3(0., 0.062, 0.031),
                    g + vec3(0., 0.123, 0.0615),
                    g + vec3(0.127, 0.137, 0.07),
                ],
                0.014,
            );
            let top = vec3(-0.709, 0.649 + rear * 1.49, rear);
            door.line(
                SEAL,
                &[top, vec3(-0.68, 1.054, 0.272), vec3(-0.67, bottom, 0.173)],
                0.018,
            );
            top
        } else {
            vec3(-inner, belt, rear)
        };
        door.line(
            SEAL,
            &[vec3(-inner, belt, front), leading, trailing, rear_end],
            0.018,
        );
        if kind != Tractor {
            // The metal return at the rear of the shell gives the latch
            // a solid edge when the door is seen almost end-on.
            let x = if kind == Pickup { 0.899 } else { 1.081 };
            door.face(
                SEAL,
                vec3(-(x + inner) * 0.5, (base + belt) * 0.5, rear - 0.011),
                vec3(x - inner + 0.031, belt - base, 0.02),
                0.009,
            );
            body.face(
                SEAL,
                vec3(-(x + inner) * 0.5, (base + belt) * 0.5, rear + 0.017),
                vec3(x - inner + 0.031, belt - base, 0.031),
                0.009,
            );
            body.panel(
                GRAPHITE,
                vec3(-inner, bottom - 0.021, mid_z),
                vec3(0.155, 0.042, width),
                0.014,
            );
            body.panel(
                STEEL,
                vec3(-inner, bottom + 0.001, mid_z),
                vec3(0.098, 0.007, width * 0.755),
                0.003,
            );
            if kind != Pickup {
                // A grab rail next to the stationary stair, clear of the
                // swinging leaf and the operator's elbow.
                let g = contacts.grab;
                body.line(
                    SATIN,
                    &[
                        g + vec3(0.065, -0.241, 0.),
                        g - Vec3::Y * 0.234,
                        g + Vec3::Y * 0.234,
                        g + vec3(0.079, 0.241, 0.),
                    ],
                    0.016,
                );
            }
        }
    }
    door
}

fn boarding_panel() -> Kit {
    let mut panel = Kit::default();
    for side in SIDES {
        let z = 0.921 + side * 0.221;
        panel.side(
            GLASS,
            vec3(1.125, 1.534, z),
            vec3(0.023, 1.561, 0.404),
            0.029,
        );
        for edge in SIDES {
            panel.side(
                SEAL,
                vec3(1.121, 1.398, z + edge * 0.209),
                vec3(0.046, 1.883, 0.031),
                0.012,
            );
        }
        for y in [0.756, 1.611, 2.312] {
            panel.side(SEAL, vec3(1.122, y, z), vec3(0.047, 0.049, 0.419), 0.012);
        }
        panel.side(INK, vec3(1.118, 0.603, z), vec3(0.064, 0.301, 0.439), 0.017);
        panel.side(GOLD, vec3(1.151, 0.49, z), vec3(0.009, 0.04, 0.419), 0.004);
    }
    let p = vec3(1.151, 1.328, 0.558);
    panel.line(
        SATIN,
        &[
            p + vec3(-0.031, 0.147, 0.),
            p + Vec3::Y * 0.147,
            p - Vec3::Y * 0.147,
            p + vec3(-0.031, -0.147, 0.),
        ],
        0.014,
    );
    panel
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ray from the outer edge of the seat through the original side wall.
    // Count only real faces so discarded triangles cannot pass this test.
    fn hits(body: &Kit, side: f32, y: f32, z: f32) -> bool {
        body.triangles().any(|[a, b, c]| {
            let e = (b - a).yz();
            let f = (c - a).yz();
            let p = vec2(y, z) - a.yz();
            let det = e.perp_dot(f);
            if det.abs() < 1e-9 {
                return false;
            }
            let u = p.perp_dot(f) / det;
            let v = e.perp_dot(p) / det;
            let x = a.x + u * (b.x - a.x) + v * (c.x - a.x);
            u >= 0. && v >= 0. && u + v <= 1. && x * side > 0.6
        })
    }

    #[test]
    fn moving_panels_leave_an_open_cab_at_window_and_waist_height() {
        for (kind, z, waist, window) in [
            (Pickup, -0.352, 0.738, 1.269),
            (Tractor, 0.135, 1.021, 1.712),
            (Bus, 0.769, 1.118, 1.837),
            (Semi, -0.938, 1.193, 1.829),
            (Firetruck, -0.883, 1.297, 1.829),
        ] {
            let side = if kind == Bus { 1. } else { -1. };
            let mut cab = coachwork(kind);
            let moving = open_cab(&mut cab, kind);
            for y in [waist, window] {
                assert!(hits(&moving, side, y, z), "missing {kind:?} door at {y}");
                assert!(!hits(&cab, side, y, z), "blocked {kind:?} doorway at {y}");
            }
        }
    }

    #[test]
    fn swept_coachwork_stays_in_its_bay() {
        for kind in [Pickup, Tractor, Bus, Semi, Firetruck] {
            let mut cab = coachwork(kind);
            let door = open_cab(&mut cab, kind);
            let tail = f32::from(kind.footprint_length_tiles()) * 4. - 2.;
            cab.check(tail);
            door.check(tail);
            let motion = super::super::super::access::door(kind, None);
            // Check triangle edges because the middle of a long pull bar
            // has no vertices; both end caps are far away from the grip.
            let nearest = door
                .triangles()
                .flat_map(|[a, b, c]| [(a, b), (b, c), (c, a)])
                .map(|(a, b)| {
                    let edge = b - a;
                    let t = (motion.handle - a).dot(edge) / edge.length_squared().max(1e-10);
                    a.lerp(b, t.clamp(0., 1.)).distance(motion.handle)
                })
                .fold(f32::INFINITY, f32::min);
            assert!(nearest < 0.026, "{kind:?} latch is {nearest} from the door");
            for i in 0..=16 {
                let swing = motion.motion(i as f32 / 16.);
                for p in door.vertices() {
                    let world = swing.transform_point(p);
                    assert!(
                        world.x.abs() < 1.97 && world.z > -2.,
                        "{kind:?} at {world:?}"
                    );
                }
            }
        }
    }
}
