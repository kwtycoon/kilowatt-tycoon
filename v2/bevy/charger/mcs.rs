//! A truck-height dispenser with an adjacent ventilated coolant cabinet.
//! The service-door frame, light channel and live screen share the station
//! hardware. The extra width stays on the side away from the hanging lead.
use super::*;
use Plane::{Front, Left, Rear, Side, Top};

const GRAPHITE: u32 = 0x252e36;
const TRIM: u32 = 0xeab343;

// Two visible facets per folded blade. Its ends and back are inside the
// grille. A full bevelled enclosure per blade would exceed the mesh budget.
fn fins(batch: &mut Batch, face: Plane, origin: Vec3, width: f32, count: usize, pitch: f32) {
    for row in 0..count {
        let at = origin + face.map(0., pitch * row as f32, 0.);
        let i = batch.offset();
        for (height, rise, shade, slope) in [
            (-0.006, 0.010, 0x252f39, 0.0),
            (0.002, 0.010, 0x50606c, 0.3),
            (0.009, 0., 0x64727c, 1.0),
        ] {
            for x in [-width * 0.5, width * 0.5] {
                batch.vertex(
                    at + face.map(x, height, rise),
                    face.map(0., slope, 1.).normalize(),
                    tint(shade),
                );
            }
        }
        for a in [i, i + 2] {
            batch.indices.extend([a, a + 1, a + 2, a + 1, a + 3, a + 2]);
        }
    }
}

// Raised enamel strokes stay legible without adding a texture or font.
fn mark(batch: &mut Batch, plane: Plane, at: Vec3, scale: f32, mw: bool) {
    let mut line = |x: f32, path: &[(f32, f32)]| {
        for pair in path.windows(2) {
            let a = Vec2::from(pair[0]);
            let b = Vec2::from(pair[1]);
            let dir = (b - a).normalize();
            let normal = dir.perp() * 0.085;
            let i = batch.offset();
            let (a, b) = (a - dir * 0.075, b + dir * 0.075);
            for p in [a - normal, b - normal, b + normal, a + normal] {
                batch.vertex(
                    at + plane.map((x + p.x) * scale, (p.y - 0.5) * scale, 0.),
                    plane.map(0., 0., 1.),
                    tint(IVORY),
                );
            }
            batch.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    };
    let m = [(-0.34, 0.), (-0.34, 1.), (0., 0.40), (0.34, 1.), (0.34, 0.)];
    if mw {
        line(-1.04, &[(-0.16, 0.80), (0., 1.), (0., 0.)]);
        line(-0.17, &m);
        line(
            0.88,
            &[(-0.40, 1.), (-0.23, 0.), (0., 0.52), (0.23, 0.), (0.40, 1.)],
        );
    } else {
        line(-1., &m);
        line(
            0.,
            &[
                (0.30, 1.),
                (-0.19, 1.),
                (-0.31, 0.87),
                (-0.31, 0.13),
                (-0.19, 0.),
                (0.30, 0.),
            ],
        );
        line(
            0.94,
            &[
                (0.30, 1.),
                (-0.20, 1.),
                (-0.31, 0.87),
                (-0.31, 0.61),
                (-0.20, 0.50),
                (0.19, 0.50),
                (0.30, 0.38),
                (0.30, 0.11),
                (0.19, 0.),
                (-0.31, 0.),
            ],
        );
    }
}

impl Parts {
    pub(super) fn cooling_tower(&mut self) {
        let s = size(MCS);
        let (x, h, d) = (-s.width * 0.5 - 0.164, s.height, s.depth);
        let cap = h - 0.168;
        let w = 0.446;
        // Continuous plinth, gasket and roof bridge the two compartments.
        self.steel.fold(
            Top,
            vec3(x, 0.001, 0.),
            w + 0.06,
            d + 0.098,
            0.067,
            0x918b85,
        );
        self.rubber.fold(
            Top,
            vec3(x, 0.057, 0.),
            w - 0.022,
            d - 0.022,
            0.139,
            GRAPHITE,
        );
        self.enamel.case(
            Top,
            vec3(x, (cap + 0.185) * 0.5, 0.),
            vec3(w, cap - 0.185, d - 0.016),
            0.047,
            IVORY,
        );
        self.wrap.case(
            Top,
            vec3(x, cap + 0.084, 0.),
            vec3(w + 0.022, 0.168, d + 0.019),
            0.056,
            0xffffff,
        );
        self.stripes.case(
            Top,
            vec3(x, cap + 0.0504, 0.),
            vec3(w + 0.027, 0.0205, d + 0.024),
            0.056,
            IVORY,
        );
        self.led.case(
            Top,
            vec3(x, cap + 0.1097, 0.),
            vec3(w + 0.031, 0.019, d + 0.026),
            0.056,
            0xffffff,
        );
        self.steel.fold(
            Top,
            vec3(x, h - 0.005, 0.),
            w - 0.050,
            d - 0.074,
            0.011,
            ALLOY,
        );
        let lid = vec3(x, h + 0.012, 0.);
        self.rubber
            .fold(Top, lid - Vec3::Y * 0.008, 0.312, d - 0.16, 0.016, GRAPHITE);
        fins(
            &mut self.steel,
            Top,
            lid + vec3(0., 0.006, 0.192),
            0.29,
            13,
            0.032,
        );

        // Large intake grilles on both approaches. Each louvre has a dark
        // underside and a folded lip that catches light as the camera turns.
        for (face, sign) in [(Front, 1.), (Rear, -1.)] {
            let p = |y, offset| vec3(x, y, sign * (0.5 * d + offset));
            self.rubber
                .fold(face, p(1.07, -0.009), 0.351, 1.64, 0.022, GRAPHITE);
            self.steel
                .fold(face, p(1.07, 0.012), 0.323, 1.605, 0.006, 0x536068);
            self.rubber
                .fold(face, p(1.07, 0.017), 0.302, 1.582, 0.008, 0x141b23);
            fins(&mut self.steel, face, p(0.313, 0.023), 0.28, 43, 0.030);
            self.enamel
                .fold(face, p(1.615, 0.024), 0.278, 0.014, 0.006, TRIM);
            mark(&mut self.enamel, face, p(1.737, 0.027), 0.081, false);
            for side in [-1., 1.] {
                for y in [0.269, 1.87] {
                    self.steel
                        .screw(face, p(y, 0.014) + Vec3::X * (side * 0.160), 0.012);
                }
            }
        }
        let left = x - 0.5 * w;
        self.rubber.fold(
            Left,
            vec3(left + 0.002, 1.063, 0.),
            d - 0.145,
            1.553,
            0.009,
            GRAPHITE,
        );
        fins(
            &mut self.steel,
            Left,
            vec3(left - 0.006, 0.315, 0.),
            d - 0.174,
            55,
            0.027,
        );
        // Repeat the rating next to the dock. Visible even with the truck
        // occluding the service face.
        let badge = vec3(0.5 * s.width + 0.014, 1.481, 0.);
        self.rubber
            .fold(Side, badge - Vec3::X * 0.01, 0.406, 0.168, 0.019, GRAPHITE);
        mark(&mut self.enamel, Side, badge + Vec3::X * 0.010, 0.090, true);
        let p = badge + vec3(0.012, -0.115, 0.);
        self.enamel
            .fold(Side, p - Vec3::X * 0.023, 0.362, 0.012, 0.006, TRIM);
    }
}
