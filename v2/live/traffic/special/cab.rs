//! Cab furnishings and details common to several classes.
use super::*;

pub(super) const SEAL: Finish = (0, 0x101316);
pub(super) const SATIN: Finish = (1, 0x9b9fa6);
pub(super) const VINYL: Finish = (0, 0x373637);

impl Kit {
    /// Derive both the furniture and the wheel from the very same contact
    /// points as the driver. The upholstery rises 84 mm above the seat pan.
    pub(super) fn driver(&mut self, kind: VehicleType, width: f32) {
        let seat = super::super::driver_seat(kind).expect("coachbuilt driving position");
        self.seat(seat.hip - Vec3::Y * 0.084, width);
        let height = seat.hip.y - seat.foot[0].y - 0.131;
        let base = vec3(seat.hip.x, seat.foot[0].y, seat.hip.z);
        self.panel(
            GRAPHITE,
            base + Vec3::Y * (height * 0.5),
            vec3(width * 0.716, height, width * 0.76),
            0.046,
        );
        for y in [0.3, 0.52, 0.74] {
            self.panel(
                SEAL,
                base + Vec3::Y * (height * y),
                vec3(width * 0.78, 0.031, width * 0.848),
                0.041,
            );
        }
        let [left, right] = seat.grips;
        self.controls(left.midpoint(right), left.distance(right) * 0.5);
    }
    pub(super) fn seat(&mut self, p: Vec3, w: f32) {
        let backing = (0, 0x302f31);
        let fabric = (0, 0x69675f);
        let q = Quat::from_rotation_x(0.131);
        self.panel(backing, p, vec3(w, 0.136, w), 0.079);
        self.panel(
            fabric,
            p + Vec3::Y * 0.057,
            vec3(w * 0.83, 0.054, w * 0.91),
            0.072,
        );
        let back = p + vec3(0., w * 0.633, w * 0.452);
        self.cushion(backing, back, vec3(w, 1.307 * w, 0.128), 0.057, q);
        self.cushion(
            fabric,
            back - Vec3::Z * 0.052,
            vec3(w * 0.683, 1.157 * w, 0.057),
            0.024,
            q,
        );
        for s in SIDES {
            // A raised seam and rounded outside bolster follow the same
            // backrest rake as the fabric insert and stitched shoulder roll.
            let local = |u, v| back + q * vec3(s * w * u, w * v, -0.075);
            self.cushion(
                (0, 0x434348),
                local(0.4, -0.035),
                vec3(w * 0.189, w * 1.136, 0.073),
                0.031,
                q,
            );
            self.tube(
                (0, 0x898781),
                local(0.304, -0.386),
                local(0.304, 0.452),
                0.004,
            );
            self.tube(
                STEEL,
                back + vec3(s * 0.081, w * 0.607, 0.024),
                back + vec3(s * 0.081, w * 0.771, 0.044),
                0.012,
            );
        }
        self.face(
            backing,
            back + vec3(0., w * 0.859, 0.041),
            vec3(w * 0.653, w * 0.457, 0.157),
            0.064,
        );
    }
    fn controls(&mut self, p: Vec3, r: f32) {
        let axis = vec3(0., 0.455, 0.89).normalize();
        self.tube(INK, p, p - axis * 0.329, 0.05);
        self.hoop(SEAL, p, axis, r, 0.017);
        self.tube(VINYL, p - axis * 0.022, p + axis * 0.027, r * 0.452);
        for d in [Vec3::X, Vec3::NEG_X, vec3(0., -0.89, 0.455)] {
            self.tube(INK, p + d * 0.042, p + d * r, 0.019);
            self.beam(
                GRAPHITE,
                p + d * r * 0.24 + axis * 0.009,
                p + d * r * 0.945 + axis * 0.009,
                0.033,
                0.032,
            );
        }
        self.tube(GRAPHITE, p + axis * 0.027, p + axis * 0.032, r * 0.33);
        self.tube(STEEL, p + axis * 0.032, p + axis * 0.037, r * 0.141);
    }
    pub(super) fn line(&mut self, f: Finish, pts: &[Vec3], r: f32) {
        for p in pts.windows(2) {
            self.tube(f, p[0], p[1], r)
        }
    }

    pub(super) fn handle(&mut self, p: Vec3, s: f32) {
        self.side(SEAL, p, vec3(0.024, 0.073, 0.206), 0.03);
        self.side(
            SATIN,
            p + Vec3::X * 0.018 * s,
            vec3(0.037, 0.031, 0.165),
            0.014,
        );
    }
    pub(super) fn arches(&mut self, kind: VehicleType) {
        self.wheel_arch_set(kind, &axles(kind)[..split(kind)]);
    }
    pub(super) fn wheel_arch_set(&mut self, kind: VehicleType, set: &[Axle]) {
        for axle in set {
            let r = axle.radius;
            let center = vec2(r, axle.z);
            for s in SIDES {
                let x = s * (axle.track + axle.width * 0.5);
                self.arc(SEAL, x - 0.048 * s, center, r + 0.023, 0.153, 0.049);
                self.arc(
                    if kind == Pickup { LIVERY } else { GRAPHITE },
                    x - 0.002 * s,
                    center,
                    r + 0.052,
                    0.071,
                    0.028,
                );
                self.arc(
                    if kind == Pickup { LIVERY } else { INK },
                    x - 0.038 * s,
                    center,
                    r + 0.074,
                    0.074,
                    0.026,
                );
                if axle.z > 0. {
                    self.side(
                        RUBBER,
                        vec3(axle.track * s, 0.302, axle.z + r + 0.063),
                        vec3(axle.width, 0.265, 0.043),
                        0.018,
                    );
                }
            }
        }
    }
    pub(super) fn plate(&mut self, p: Vec3, kind: VehicleType) {
        let out = Vec3::Z * p.z.signum();
        let index = match kind {
            Pickup => 6,
            Bus => 7,
            Semi if p.z < 0. => 8,
            Firetruck => 9,
            Tractor => 10,
            Semi => 11,
            _ => unreachable!(),
        };
        self.face(SEAL, p, vec3(0.361, 0.183, 0.026), 0.019);
        self.face(STEEL, p + out * 0.013, vec3(0.335, 0.161, 0.009), 0.012);
        self.graphic(
            p + out * 0.018,
            out,
            vec2(0.328, 0.155),
            vehicle::plate_rect(index),
        );
        for side in SIDES {
            let screw = p + vec3(side * 0.104, 0.056, 0.);
            self.tube(SATIN, screw + out * 0.017, screw + out * 0.021, 0.005);
        }
    }
    pub(super) fn lamp(&mut self, p: Vec3, s: f32) {
        self.face(INK, p, vec3(0.449, 0.211, 0.092), 0.05);
        self.face(
            GRAPHITE,
            p - Vec3::Z * 0.028,
            vec3(0.41, 0.156, 0.061),
            0.038,
        );
        for i in [-0.114, 0., 0.114] {
            let c = p + vec3(i, 0.011, -0.065);
            self.lathe(
                STEEL,
                c,
                Vec3::NEG_Z,
                &[
                    (-0.015, 0.052),
                    (0.008, 0.054),
                    (0.014, 0.05),
                    (0.014, 0.044),
                    (0.006, 0.04),
                    (0.001, 0.032),
                ],
                20,
                false,
            );
            self.lathe(
                HEAD,
                c,
                Vec3::NEG_Z,
                &[
                    (-0.008, 0.034),
                    (0.007, 0.035),
                    (0.015, 0.029),
                    (0.019, 0.018),
                ],
                20,
                true,
            );
            self.tube(GRAPHITE, c - Vec3::Z * 0.003, c - Vec3::Z * 0.005, 0.043);
        }
        self.face(
            HEAD,
            p + vec3(0., -0.079, -0.058),
            vec3(0.377, 0.021, 0.021),
            0.01,
        );
        self.face(
            signal(s),
            p + vec3(s * 0.199, 0.008, -0.046),
            vec3(0.019, 0.126, 0.019),
            0.009,
        );
    }
}
