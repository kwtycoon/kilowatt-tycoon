//! Service faces are visible when approaching a row from the road. Thin
//! folded plates omit the hidden back and share the existing finishes.
use super::*;

impl Batch {
    fn fold(&mut self, side: Plane, at: Vec3, width: f32, height: f32, rise: f32, color: u32) {
        let (w, h) = (width * 0.5, height * 0.5);
        let corner = (w.min(h) * 0.38).min(0.023);
        let line = [
            (w, h - corner),
            (w - corner, h),
            (-w + corner, h),
            (-w, h - corner),
            (-w, -h + corner),
            (-w + corner, -h),
            (w - corner, -h),
            (w, -h + corner),
        ];
        for height in [0., rise] {
            let rim = height.min(corner * 0.76);
            for (x, y) in line {
                let normal = if height == 0. {
                    side.map(x / w, y / h, 0.38).normalize()
                } else {
                    side.map(0., 0., 1.)
                };
                self.vertex(
                    at + side.map(x - rim * x.signum(), y - rim * y.signum(), height),
                    normal,
                    tint(color),
                );
            }
        }
        self.join(8);
        self.cap(8);
    }

    fn disc(&mut self, plane: Plane, p: Vec3, r: f32, paint: u32) {
        for i in 0..24 {
            let (s, c) = (i as f32 * TAU / 24.).sin_cos();
            self.vertex(
                p + plane.map(c * r, s * r, 0.),
                plane.map(0., 0., 1.),
                tint(paint),
            );
        }
        self.cap(24);
    }
}

impl Parts {
    // At lot scale the socket is only a few pixels across. Keep the rim,
    // amber ring, insulator and contact registered to the service model.
    // The screws and individually moulded contacts live on the moving door.
    pub(super) fn socket_at_distance(&mut self, model: usize) {
        let (at, k) = instruments::isolation(model);
        self.rubber.fold(
            Plane::Front,
            at - Vec3::Z * (0.021 * k),
            0.112 * k,
            0.086 * k,
            0.014 * k,
            0x18232f,
        );
        self.steel.bore(
            at,
            Vec3::Z,
            &[(-0.007 * k, 0.037 * k), (0., 0.029 * k)],
            0xb8c3cd,
        );
        self.enamel
            .bore(at, Vec3::Z, &[(0., 0.029 * k), (0., 0.024 * k)], 0xe8ad23);
        self.rubber.disc(Plane::Front, at, 0.024 * k, 0x141c28);
        self.steel.disc(
            Plane::Front,
            at + Vec3::Z * (0.001 * k),
            0.007 * k,
            0xb69251,
        );
    }

    pub(super) fn hardware(&mut self, model: usize) {
        use Plane::*;
        let Size {
            width: w,
            height: h,
            depth: d,
            ..
        } = size(model);
        let ac = model == 1;
        let high = model == 4;
        let cap = h - if ac { 0.088 } else { 0.168 };
        // A reader can find the stall from the side even with a car in it.
        for (sign, side) in [(-1., Left), (1., Side)] {
            let meter = vec3(
                sign * (w * 0.5 + if ac { 0. } else { 0.008 }),
                cap - 0.073,
                0.,
            );
            let span = d * 0.48;
            self.rubber.fold(side, meter, span, 0.030, 0.005, BLACK);
            self.led.fold(
                side,
                meter + Vec3::X * 0.005 * sign,
                span - 0.013,
                0.014,
                0.002,
                0xffffff,
            );
        }
        if ac {
            // A removable narrow spine, fluted boot and access hatch on
            // the pedestal distinguish it from the full-height DC units.
            self.rubber
                .fold(Rear, vec3(0., 0.445, -0.077), 0.113, 0.545, 0.004, 0x13181d);
            self.steel
                .fold(Rear, vec3(0., 0.445, -0.080), 0.102, 0.531, 0.004, 0x48515a);
            for y in [0.14, 0.77] {
                self.steel
                    .fold(Front, vec3(0., y, 0.077), 0.113, 0.024, 0.005, 0x888780);
            }
            self.labels.decal(
                Front,
                vec3(0., 0.455, 0.079),
                0.095,
                0.072,
                [256, 800, 256, 192],
            );
            self.enamel.case(
                Top,
                vec3(0., 0.079, 0.),
                vec3(0.20, 0.045, 0.212),
                0.022,
                0x48494d,
            );
            return;
        }
        // A few broad stamped openings on the lid instead of an unbroken
        // flat rectangle. The live camera spends much of its time above it.
        let top = |x, z| vec3(x, h + 0.0093, z);
        let cover_w = w - 0.22;
        let count = if high { 2 } else { 1 };
        for i in 0..count {
            let x = if high {
                (i as f32 - 0.5) * cover_w * 0.50
            } else {
                0.
            };
            let width = (cover_w - 0.017) / count as f32;
            let depth = d * 0.42;
            self.labels
                .decal(Top, top(x, -0.013), width, depth, [768, 384, 256, 128]);
            for j in -4..=4 {
                let p = top(x, -0.013 + depth * j as f32 * 0.102) + Vec3::Y * 0.0004;
                self.steel
                    .fold(Top, p, width - 0.006, depth * 0.049, 0.00024, 0x949491);
            }
        }
    }

    pub(super) fn rear_hatch(&mut self, model: usize) {
        use Plane::*;
        let Size {
            width: w,
            height: h,
            depth: d,
            ..
        } = size(model);
        let ac = model == 1;
        let bottom = if ac { 0.827 } else { 0.185 };
        let cap = h - if ac { 0.088 } else { 0.168 };
        let mid = (bottom + cap) * 0.5;
        let panel = w - if ac { 0.094 } else { 0.145 };
        let rear = |x: f32, y: f32, z: f32| vec3(-x, y, -d * 0.5 - z);
        let body_color = if ac { 0xf2e7d3 } else { 0xf4ead9 };
        self.rubber.fold(
            Rear,
            rear(0., mid, 0.),
            panel,
            cap - bottom - 0.035,
            0.005,
            0x302e2e,
        );
        self.enamel.fold(
            Rear,
            rear(0., mid, 0.004),
            panel - 0.014,
            cap - bottom - 0.052,
            0.008,
            body_color,
        );
        let strip = panel - if ac { 0.076 } else { 0.089 };
        self.rubber.fold(
            Rear,
            rear(0., cap - 0.068, 0.011),
            strip,
            0.052,
            0.005,
            0x182027,
        );
        self.led.fold(
            Rear,
            rear(0., cap - 0.068, 0.016),
            strip - 0.025,
            0.020,
            0.002,
            0xffffff,
        );
        let label_y = if ac { bottom + 0.17 } else { cap - 0.511 };
        self.labels.decal(
            Rear,
            rear(0., label_y, 0.0135),
            if ac { 0.193 } else { 0.315 },
            if ac { 0.073 } else { 0.116 },
            [768, 512, 256, 96],
        );
        if ac {
            return;
        }
        let width = panel - 0.117;
        // A deep weather grille and two cam locks on the rear hatch.
        self.rubber
            .fold(Rear, rear(0., 0.586, 0.011), width, 0.526, 0.007, 0x393736);
        self.steel.fold(
            Rear,
            rear(0., 0.586, 0.018),
            width - 0.014,
            0.512,
            0.006,
            0x7a7973,
        );
        self.labels.decal(
            Rear,
            rear(0., 0.585, 0.0246),
            width - 0.026,
            0.487,
            [768, 384, 256, 128],
        );
        self.steel
            .louvres(Rear, rear(0., 0.347, 0.025), width - 0.023, 18);
        for y in [0.425, mid, cap - 0.319] {
            let end = panel * 0.5 - 0.027;
            self.steel
                .fold(Rear, rear(end, y, 0.011), 0.033, 0.127, 0.012, 0x888987);
            self.rubber
                .fold(Rear, rear(end, y, 0.023), 0.025, 0.011, 0.003, 0x352f29);
            self.steel.screw(Rear, rear(-end, y, 0.013), 0.013);
        }
        self.labels.decal(
            Rear,
            rear(-0.061, 0.999, 0.0135),
            0.166,
            0.125,
            [256, 800, 256, 192],
        );
        self.rubber.fold(
            Rear,
            rear(width * 0.29, 1.00, 0.011),
            0.046,
            0.186,
            0.009,
            0x3a4044,
        );
        self.steel.fold(
            Rear,
            rear(width * 0.29, 1.00, 0.019),
            0.030,
            0.167,
            0.008,
            0x91928d,
        );
    }

    pub(super) fn front_plate(&mut self, model: usize) {
        use Plane::Front;
        if model == 1 {
            return;
        }
        let Size {
            width: w, depth: d, ..
        } = size(model);
        // Local isolation button with a recessed surround. The service
        // legend sits just beneath the original payment glass.
        let front = |x, y, z| vec3(x, y, d * 0.5 + z);
        let k = ((w - 0.205) / 0.515).min(1.115);
        self.labels.decal(
            Front,
            front(0., 1.255 - 0.34 * k, 0.015),
            0.337 * k,
            0.104 * k,
            [384, 384, 384, 128],
        );
        let x = if model == 2 { -0.111 } else { -0.151 };
        let button = front(x, 0.626, 0.014);
        self.steel
            .disc(Front, button + Vec3::Z * 0.001, 0.068, 0x443739);
        self.enamel
            .disc(Front, button + Vec3::Z * 0.002, 0.064, 0xe8ad23);
        self.rubber.fold(
            Front,
            button + Vec3::Z * 0.002,
            0.069,
            0.069,
            0.009,
            0x24272b,
        );
        self.enamel.case(
            Front,
            button + Vec3::Z * 0.026,
            vec3(0.079, 0.079, 0.036),
            0.039,
            0xab2416,
        );
        self.labels.decal(
            Front,
            front(x, 0.390, 0.015),
            0.147,
            0.073,
            [128, 384, 256, 128],
        );
    }
}
