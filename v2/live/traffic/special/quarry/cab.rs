//! The glazing, sliding door, steps, socket and seated operator share one
//! coordinate system. The hauler has a catwalk high above its front tyre.
use super::*;

pub(in crate::live) struct Spec {
    pub center: Vec3, // floor
    pub width: f32,
    pub step_x: f32,
    pub step_z: f32,
    pub rungs: usize,
}

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(in crate::live) fn spec(kind: VehicleType) -> Spec {
    let (center, width, step_x, step_z, rungs) = match kind {
        HaulTruck => (vec3(-0.948, 2.426, -0.752), 1.312, -1.807, -1.417, 6),
        WheelLoader => (vec3(-0.274, 1.736, 3.197), 1.562, -1.383, 3.357, 4),
        Excavator => (vec3(-0.914, 1.357, 2.674), 1.157, -1.578, 2.644, 3),
        Bulldozer => (vec3(-0.228, 1.716, 3.141), 1.693, -1.624, 3.182, 4),
        _ => unreachable!(),
    };
    Spec {
        center,
        width,
        step_x,
        step_z,
        rungs,
    }
}

impl Spec {
    /// Top surface at the ladder centreline. Index zero is the yard and
    /// the last landing is the catwalk, one spacing above the final rung.
    pub(in crate::live) fn tread(&self, index: usize) -> Vec3 {
        debug_assert!(index <= self.rungs + 1);
        vec3(
            self.step_x,
            self.center.y * index as f32 / (self.rungs + 1) as f32,
            self.step_z,
        )
    }

    pub(in crate::live) fn rail(&self, side: f32, height: f32) -> Vec3 {
        self.tread(0) + vec3(0., height.clamp(0.256, self.center.y + 0.735), side * 0.32)
    }

    pub(super) fn seat(&self) -> DriverSeat {
        let hip = self.center + vec3(-0.042, 0.484, 0.148);
        let hub = hip + vec3(0., 0.368, -0.515);
        DriverSeat {
            hip,
            grips: SIDES.map(|s| hub + Vec3::X * (s * 0.172)),
            foot: SIDES.map(|s| self.center + vec3(s * 0.116 - 0.042, 0., -0.434)),
            head_max: self.center.y + 1.628,
        }
    }
    pub(super) fn door(&self) -> Doorway {
        let jamb = self.center - Vec3::X * (self.width * 0.5);
        let sill = jamb + vec3(0.106, 0., -0.056);
        Doorway {
            seat: self.seat().hip,
            sill,
            step: Some(self.tread(1)),
            ground: vec3(self.step_x - 0.547, 0., self.step_z),
            handle: jamb + vec3(-0.068, 0.726, -0.421),
            grab: jamb + vec3(-0.063, 0.941, 0.53),
            hinged: true,
            pivot: jamb,
            angle: 0.,
            slide: vec3(-0.108, 0., 1.125),
        }
    }
}

pub(super) fn fit(g: &mut Geometry, kind: VehicleType) {
    let c = spec(kind);
    let door = c.door();
    let k = &mut g.house;
    let p = c.center;
    let h = 1.68;
    let w = c.width;
    let jamb = p.x - w * 0.5;
    k.driver(kind, 0.534);
    k.panel(
        FRAME,
        p - Vec3::Y * 0.084,
        vec3(w + 0.124, 0.166, 1.528),
        0.088,
    );
    k.panel(INK, p + Vec3::Y * h, vec3(w + 0.136, 0.107, 1.573), 0.116);
    k.panel(
        PAINT,
        p + Vec3::Y * (h + 0.072),
        vec3(w + 0.159, 0.103, 1.616),
        0.115,
    );
    k.panel(
        SHADE,
        p + vec3(0., h + 0.148, 0.217),
        vec3(w * 0.656, 0.091, 0.703),
        0.107,
    );
    for i in -2..=2 {
        k.block(
            FRAME,
            p + vec3(0., h + 0.197, 0.20 + 0.082 * i as f32),
            vec3(w * 0.495, 0.014, 0.038),
        );
    }
    let light = p + vec3(0.39 * w, h + 0.102, 0.593);
    k.tube(INK, light, light + Vec3::Y * 0.096, 0.086);
    k.tube(
        AMBER,
        light + Vec3::Y * 0.095,
        light + Vec3::Y * 0.216,
        0.068,
    );
    k.hoop(LIP, light + Vec3::Y * 0.105, Vec3::Y, 0.064, 0.009);
    for s in SIDES {
        let side = p + Vec3::X * s * w * 0.5;
        for z in [-0.704, 0.702] {
            k.panel(
                INK,
                side + vec3(0., h * 0.5, z),
                vec3(0.086, h, 0.098),
                0.028,
            );
            k.block(
                GRAPHITE,
                side + vec3(s * 0.036, h * 0.5, z),
                vec3(0.024, h - 0.142, 0.045),
            );
        }
        let face = p + Vec3::Z * s * 0.703;
        k.face(PAINT, face + Vec3::Y * 0.193, vec3(w, 0.397, 0.073), 0.044);
        k.block(INK, face + Vec3::Y * 0.414, vec3(w, 0.058, 0.067));
        k.block(GLASS, face + Vec3::Y * 1.051, vec3(w - 0.05, 1.216, 0.023));
        k.panel(
            INK,
            face + vec3(0., 1.557, s * 0.04),
            vec3(w - 0.077, 0.145, 0.073),
            0.019,
        );
        let lamp = face + vec3((w * 0.5 - 0.148) * s, 1.561, s * 0.067);
        k.face(
            if s > 0. { TAIL } else { HEAD },
            lamp,
            vec3(0.138, 0.074, 0.038),
            0.017,
        );
        let ear = side + vec3(s * 0.134, 1.183, -0.731);
        k.line(
            INK,
            &[side + vec3(0., 1.497, -0.686), ear + Vec3::Y * 0.24, ear],
            0.019,
        );
        k.face(INK, ear, vec3(0.156, 0.299, 0.069), 0.031);
        k.face(
            STEEL,
            ear + Vec3::Z * 0.036,
            vec3(0.128, 0.269, 0.014),
            0.024,
        );
        let leaf = if s < 0. { &mut g.door } else { &mut *k };
        leaf.side(
            PAINT,
            side + Vec3::Y * 0.274,
            vec3(0.055, 0.548, 1.317),
            0.035,
        );
        leaf.block(GLASS, side + Vec3::Y * 1.071, vec3(0.014, 1.108, 1.304));
        for y in [0.052, 0.558, 0.795, 1.597] {
            leaf.block(INK, side + Vec3::Y * y, vec3(0.062, 0.053, 1.344));
        }
        for z in [-0.626, 0.624] {
            leaf.block(INK, side + vec3(0., 0.839, z), vec3(0.073, 1.605, 0.052));
        }
        leaf.side(
            SHADE,
            side + vec3(s * 0.029, 0.205, 0.),
            vec3(0.009, 0.111, 1.144),
            0.026,
        );
        leaf.side(
            BLUE,
            side + vec3(s * 0.032, 0.237, 0.),
            vec3(0.01, 0.053, 1.094),
            0.02,
        );
    }
    let d = &mut g.door;
    d.side(
        INK,
        door.handle + Vec3::X * 0.036,
        vec3(0.029, 0.29, 0.119),
        0.019,
    );
    d.tube(
        STEEL,
        door.handle - Vec3::Y * 0.094,
        door.handle + Vec3::Y * 0.094,
        0.017,
    );
    k.line(
        LIP,
        &[
            vec3(jamb, 0.513 + p.y, p.z + 0.594),
            door.grab - Vec3::Y * 0.341,
            door.grab + Vec3::Y * 0.354,
            vec3(jamb, p.y + 1.344, p.z + 0.594),
        ],
        0.023,
    );
    let blade = p + vec3(-0.164, 0.884, -0.736);
    k.tube(INK, p + vec3(0.237, 0.429, -0.767), blade, 0.015);
    k.tube(INK, blade - Vec3::Y * 0.294, blade + Vec3::Y * 0.369, 0.011);
    let dash = p + vec3(0., 0.694, -0.588);
    k.panel(INK, dash, vec3(w - 0.114, 0.183, 0.24), 0.053);
    k.face(
        GRAPHITE,
        dash + vec3(0.342, 0.215, 0.),
        vec3(0.311, 0.254, 0.074),
        0.031,
    );
    k.face(
        (3, 0x196971),
        dash + vec3(0.342, 0.215, 0.041),
        vec3(0.265, 0.197, 0.009),
        0.017,
    );

    // Perforated stair treads and yellow fall rails. The high deck wraps
    // around the front tyre, with the ladder in the recess at the nose.
    let frame = &mut g.undercarriage;
    for s in SIDES {
        let end = c.rail(s, p.y);
        frame.tube(FRAME, c.rail(s, 0.256), end, 0.037);
        let top = c.rail(s, p.y + 0.735);
        frame.line(
            PAINT,
            &[end - Vec3::Y * 0.288, top, top + Vec3::X * 0.157],
            0.024,
        );
    }
    for i in 1..=c.rungs {
        let foot = c.tread(i) - Vec3::Y * 0.026;
        frame.panel(PLATE, foot, vec3(0.229, 0.045, 0.688), 0.023);
        frame.block(LIP, foot - Vec3::X * 0.112, vec3(0.014, 0.032, 0.626));
        for n in -3..=3 {
            frame.block(
                INK,
                foot + vec3(0., 0.021, n as f32 * 0.083),
                vec3(0.117, 0.009, 0.032),
            );
        }
    }
    k.panel(
        GRAPHITE,
        vec3((jamb + c.step_x) * 0.5, p.y - 0.044, p.z - 0.193),
        vec3((jamb - c.step_x).abs() + 0.182, 0.083, 1.588),
        0.045,
    );

    // Separate flat hardware plate gives the socket gasket full contact.
    let socket = port(kind);
    frame.side(
        FRAME,
        socket + Vec3::X * 0.356,
        vec3(0.63, 0.609, 0.622),
        0.045,
    );
    frame.side(
        PAINT,
        socket + Vec3::X * 0.079,
        vec3(0.153, 0.587, 0.605),
        0.053,
    );
    frame.side(
        INK,
        socket + Vec3::X * 0.014,
        vec3(0.028, 0.474, 0.411),
        0.049,
    );
    frame.side(
        BLUE,
        socket + vec3(-0.012, 0.244, 0.),
        vec3(0.023, 0.028, 0.399),
        0.01,
    );
    for y in SIDES {
        for z in SIDES {
            let bolt = socket + vec3(-0.012, 0.229 * y, 0.237 * z);
            frame.tube(STEEL, bolt, bolt + Vec3::X * 0.026, 0.017);
        }
    }
}
