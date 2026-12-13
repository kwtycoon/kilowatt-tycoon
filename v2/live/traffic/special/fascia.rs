//! Hardpoints in unscaled GLB space (-Z forward), measured on the actual
//! bumper skins. Each of the four bodies has a different skirt and rake.
use super::{cab::*, *};

struct Skirt {
    // Reverse optics tuck into the lower valance. The turn optics and
    // ultrasonic parking sensors sit higher, following the bumper curve.
    projector: Vec3,
    width: f32,
    signal: Vec3,
    sensor: Vec3,
    front: Vec3,
}

const SKIRTS: [Skirt; 4] = [
    Skirt {
        projector: vec3(0.359, 0.331, 2.275),
        width: 0.139,
        signal: vec3(0.667, 0.532, 2.245),
        sensor: vec3(0.369, 0.516, 2.313),
        front: vec3(0.387, 0.497, -2.165),
    },
    Skirt {
        projector: vec3(0.431, 0.328, 2.026),
        width: 0.161,
        signal: vec3(0.652, 0.511, 1.966),
        sensor: vec3(0.342, 0.494, 2.025),
        front: vec3(0.407, 0.56, -2.057),
    },
    Skirt {
        projector: vec3(0.563, 0.422, 2.487),
        width: 0.195,
        signal: vec3(0.706, 0.611, 2.442),
        sensor: vec3(0.364, 0.586, 2.487),
        front: vec3(0.407, 0.52, -2.392),
    },
    Skirt {
        projector: vec3(0.457, 0.364, 2.417),
        width: 0.239,
        signal: vec3(0.65, 0.54, 2.351),
        sensor: vec3(0.354, 0.517, 2.405),
        front: vec3(0.449, 0.52, -2.253),
    },
];

fn sensors(k: &mut Kit, center: Vec3, out: Vec3) {
    k.lathe(
        SEAL,
        center,
        out,
        &[
            (-0.016, 0.019),
            (0.003, 0.019),
            (0.005, 0.017),
            (0.005, 0.013),
            (0.003, 0.012),
        ],
        16,
        false,
    );
    k.lathe(
        GRAPHITE,
        center,
        out,
        &[(-0.005, 0.014), (0.004, 0.013)],
        16,
        true,
    );
}

pub(super) fn car(i: usize) -> Kit {
    let mut k = Kit::default();
    let src = &SKIRTS[i];
    if i == 2 {
        // The SUV's original exhaust box closed the gap between its apron
        // and floor. Give the EV a continuous lower valance with a lip that
        // rolls underneath the battery tray, behind the reversing optics.
        k.body(
            INK,
            &[
                (0.273, 1.328, 1.997, 2.284, 0.101),
                (0.293, 1.451, 1.978, 2.376, 0.092),
                (0.327, 1.568, 1.968, 2.428, 0.117),
                (0.384, 1.624, 1.96, 2.449, 0.133),
                (0.429, 1.586, 1.969, 2.433, 0.128),
            ],
        );
        k.face(
            GRAPHITE,
            vec3(0., 0.341, 2.434),
            vec3(0.931, 0.057, 0.032),
            0.022,
        );
        for j in -2..=2 {
            let x = j as f32 * 0.171;
            k.beam(
                INK,
                vec3(x, 0.28, 2.298),
                vec3(x, 0.328, 2.453),
                0.029,
                0.03,
            );
        }
    }
    for s in SIDES {
        let reflect = |p: Vec3| p * vec3(s, 1., 1.);
        let p = reflect(src.projector);
        let w = src.width;
        // A satin rim, charcoal liner and a pair of short reversing bars
        // replace the original exhaust tips on the three converted shells.
        k.face(SEAL, p - Vec3::Z * 0.046, vec3(w, 0.108, 0.108), 0.045);
        k.face(
            SATIN,
            p + Vec3::Z * 0.006,
            vec3(w - 0.008, 0.087, 0.014),
            0.036,
        );
        k.face(
            INK,
            p + Vec3::Z * 0.014,
            vec3(w - 0.018, 0.075, 0.012),
            0.029,
        );
        for y in [-0.013, 0.013] {
            k.face(
                REVERSE,
                p + vec3(0., y, 0.021),
                vec3(w - 0.054, 0.015, 0.006),
                0.006,
            );
        }
        // Follow the wrap at each corner so the lenses don't float over it.
        let p = reflect(src.signal);
        let q = Quat::from_rotation_y(s * 0.293) * Quat::from_rotation_x(PI * 0.5);
        k.cushion(
            SEAL,
            p - q * Vec3::Y * 0.006,
            vec3(0.17, 0.038, 0.035),
            0.016,
            q,
        );
        for j in -2..=2 {
            k.cushion(
                signal(s),
                p + q * vec3(j as f32 * 0.029, 0.013, 0.),
                vec3(0.026, 0.006, 0.015),
                0.005,
                q,
            );
        }
        sensors(
            &mut k,
            reflect(src.sensor),
            vec3(s * 0.12, -0.049, 1.).normalize(),
        );
        sensors(
            &mut k,
            reflect(src.front),
            vec3(s * 0.187, 0., -1.).normalize(),
        );
    }
    k
}

pub(super) fn prepare(meshes: &mut Assets<Mesh>) -> [Model; 4] {
    std::array::from_fn(|i| car(i).bake(meshes))
}

impl Parts {
    pub(in crate::live::traffic) fn fascia(&self, parent: &mut ChildSpawnerCommands, v: u32) {
        let (i, scale) = vehicle::assembly(v);
        parent
            .spawn((
                Transform::from_scale(Vec3::splat(scale)),
                Visibility::Inherited,
            ))
            .with_children(|p| self.draw(p, &self.fascias[i], &self.finishes[INK.0]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ray through each fitting parallel to the longitudinal axis. Measure
    // against the outside shell, excluding the exhaust parts we remove.
    fn depth(p: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
        let u = b - a;
        let v = c - a;
        let d = (p - a).truncate();
        let det = u.truncate().perp_dot(v.truncate());
        if det.abs() < 1e-10 {
            return None;
        }
        let s = d.perp_dot(v.truncate()) / det;
        let t = u.truncate().perp_dot(d) / det;
        if s < 0. || t < 0. || s + t > 1. {
            return None;
        }
        Some(p.z.signum() * (p.z - (a.z + s * u.z + t * v.z)))
    }

    #[test]
    fn bumper_fittings_reach_the_skin_without_recessing_the_lenses() {
        for (i, name) in [
            "electric-fastback",
            "hot-hatchback",
            "luxury-suv",
            "sport-sedan",
        ]
        .into_iter()
        .enumerate()
        {
            let skirt = &SKIRTS[i];
            // Input metres are unscaled. Map-size scaling is a parent
            // transform shared by all front and rear fittings.
            car(i).check_bounds(-2.41, 2.52);
            let points = SIDES.map(|sign| {
                [skirt.front, skirt.sensor, skirt.signal, skirt.projector]
                    .map(|p| p * vec3(sign, 1., 1.))
            });
            let mut gaps = [[f32::INFINITY; 4]; 2];
            vehicle::tests::inspect_mesh(name, "Body", |material, vertices, indices| {
                if matches!(material, "Gap" | "Exhaust" | "LED_Red") {
                    return;
                }
                for face in indices.as_chunks::<3>().0 {
                    let triangle = face.map(|j| vertices[j]);
                    if triangle.iter().all(|p| p.z.abs() < 1.88 || p.y > 0.72) {
                        continue;
                    }
                    for (pins, distances) in points.iter().zip(&mut gaps) {
                        for (&p, gap) in pins.iter().zip(distances) {
                            if let Some(d) = depth(p, triangle) {
                                *gap = gap.min(d);
                            }
                        }
                    }
                }
            });
            for distances in gaps {
                for (d, max) in distances.into_iter().zip([0.006, 0.006, 0.007, 0.094]) {
                    assert!(
                        (0.0..max).contains(&d),
                        "{name} bumper fitting {d} m off surface"
                    );
                }
            }
        }
    }
}
