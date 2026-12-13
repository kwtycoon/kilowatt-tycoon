//! Quarry markings and weathering. Fixed seeds keep the same load between
//! the working plant, the charging lane and a repeated take.
use super::*;
use rand::{Rng, SeedableRng, rngs::StdRng};

fn rock(k: &mut Kit, p: Vec3, d: Vec3, shade: u32, ang: f32) {
    let mut base = [Vec3::ZERO; 7];
    let mut lip = base;
    let q = Quat::from_euler(
        EulerRot::ZYX,
        0.319 * (ang * 3.1).sin(),
        ang,
        0.438 * (ang * 7.9).cos(),
    );
    let at = |a: Vec3| p + q * (a * d);
    for j in 0..7 {
        let a = j as f32 * TAU / 7.;
        let (s, c) = a.sin_cos();
        let rough = 0.913 + 0.197 * (3. * a + ang * 27.).sin();
        let bevel = 0.685 + 0.162 * (a * 4. + ang * 9.81).cos();
        base[j] = at(vec3(c * rough, -0.421 + 0.108 * c, s * rough));
        lip[j] = at(vec3(
            c * bevel + 0.073,
            0.51 + 0.114 * s + 0.156 * (2. * a + ang).cos(),
            s * bevel,
        ));
    }
    let up = at(vec3(0.147, 0.829, -0.071));
    let bottom = at(vec3(-0.095, -0.64, 0.072));
    for j in 0..7 {
        let n = (j + 1) % 7;
        k.quad((0, shade), [base[j], lip[j], lip[n], base[n]]);
        k.quad((0, shade), [lip[j], up, lip[n], lip[j]]);
        k.quad((0, shade), [base[j], base[n], bottom, base[j]]);
    }
}

pub(super) fn load(p: Vec3, r: Vec3, n: usize) -> Kit {
    let mut k = Kit::default();
    let mut rng = StdRng::seed_from_u64(42);
    let shades = [
        0xda875a, 0xe59357, 0xe37e4d, 0xbd6937, 0xe48f58, 0xc87857, 0xb36e4a, 0xffad76, 0xaa7059,
    ];
    let profile = |u: f32, v: f32| {
        let taper = (1. - u.abs().powf(1.794)) * (1. - v.abs().powf(2.119));
        let load =
            0.966 + 0.125 * (v * 4.521 - u * 3.738).sin() + 0.071 * (u * 10.81 + v * 2.343).cos();
        p + r * vec3(u, load * taper.max(0.), v)
    };
    let mut pts = Vec::new();
    for iz in 0..=18 {
        for ix in 0..=10 {
            let at = profile(ix as f32 / 5. - 1., iz as f32 / 9. - 1.);
            let a = pts.len();
            pts.push(at + Vec3::Y * r.y * rng.random_range(-0.054..0.044));
            if iz > 0 && ix > 0 {
                k.quad(
                    (0, shades[rng.random_range(0..3)]),
                    [pts[a - 12], pts[a - 1], pts[a], pts[a - 11]],
                );
            }
        }
    }
    // Close the outer face against the steel floor. The shallow scoop
    // flares out ahead of its lip while the dump bed is nearly vertical.
    let toe = |a: Vec3| {
        if r.z < 1. {
            let v = (a.z - p.z) / r.z;
            vec3(a.x * 1.015, 0.32 + 0.08 * v, p.z + v * 0.46 - 0.12)
        } else {
            a - Vec3::Y * 0.56
        }
    };
    for (first, step, count) in [(0, 1, 10), (10, 11, 18), (208, -1, 10), (198, -11, 18)] {
        for i in 0..count {
            let a = pts[(first + i * step) as usize];
            let b = pts[(first + (i + 1) * step) as usize];
            let shade = shades[rng.random_range(2..7)];
            k.quad((0, shade), [a, b, toe(b), toe(a)]);
            if r.z < 1. {
                let along = (b - a).normalize_or_zero();
                let outward = Vec3::Y.cross(along);
                for _ in 0..3 {
                    let v = a.lerp(b, rng.random_range(0.12..0.88));
                    let p = v.lerp(toe(v), rng.random_range(0.1..0.86)) - outward * 0.022;
                    let d = vec3(1.12, 1., 0.85) * rng.random_range(0.042..0.117);
                    rock(
                        &mut k,
                        p,
                        d,
                        shades[rng.random_range(0..8)],
                        rng.random_range(0.0..TAU),
                    );
                }
            }
        }
    }
    let fines = if cfg!(target_arch = "wasm32") { 0 } else { n };
    for i in 0..n + fines {
        let u = rng.random_range(-0.919..0.919);
        let v = rng.random_range(-0.943..0.943);
        let size = if i < n {
            0.041 + rng.random::<f32>().powi(2) * 0.177
        } else {
            rng.random_range(0.013..0.044)
        };
        let scale = r.y.min(1.);
        let hue = shades[rng.random_range(0..shades.len())];
        rock(
            &mut k,
            profile(u, v),
            vec3(
                1.,
                rng.random_range(0.683..1.054),
                rng.random_range(0.771..1.263),
            ) * (size * scale),
            hue,
            rng.random_range(0.0..TAU),
        );
    }
    k
}

impl Kit {
    pub(super) fn axle_pin(&mut self, p: Vec3, r: f32, w: f32) {
        self.tube(INK, p - Vec3::X * w, p + Vec3::X * w, r);
        for s in SIDES {
            let face = p + Vec3::X * (w * s);
            self.tube(STEEL, face, face + Vec3::X * (0.021 * s), r * 0.721);
            self.tube(
                GRAPHITE,
                face + Vec3::X * (0.023 * s),
                face + Vec3::X * (0.038 * s),
                r * 0.29,
            );
        }
    }

    /// Chamfered steel box with a vented access panel.
    pub(super) fn battery(&mut self, p: Vec3, d: Vec3) {
        self.panel(FRAME, p, d, 0.07);
        for s in SIDES {
            let face = p + Vec3::X * (s * d.x * 0.5);
            self.side(INK, face, vec3(0.025, d.y * 0.834, d.z * 0.85), 0.056);
            for i in 0..9 {
                let rib = face + vec3(s * 0.027, (i as f32 - 4.) * d.y * 0.078, 0.);
                self.block(PLATE, rib, vec3(0.041, 0.03, d.z * 0.78));
            }
            for z in SIDES {
                let bar = face + vec3(s * 0.036, 0., d.z * 0.364 * z);
                self.block(FRAME, bar, vec3(0.031, d.y * 0.798, 0.052));
            }
        }
    }

    /// Two-digit fleet code with the fast-charge flash ahead of it.
    pub(super) fn fleet_id(&mut self, p: Vec3, h: f32, number: usize) {
        let s = p.x.signum();
        let face = Vec3::X * s;
        let label = |y: f32, z: f32| p + vec3(s * 0.009, y, -z * s) * h;
        self.side(INK, p, vec3(0.011, h * 1.285, h * 2.607), h * 0.092);
        for (i, n) in [number / 10, number % 10].into_iter().enumerate() {
            let bits = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f][n];
            let z = i as f32 * 0.765 + 0.006;
            for (a, (u, v)) in [
                (0., 0.445),
                (0.248, 0.219),
                (0.248, -0.219),
                (0., -0.445),
                (-0.248, -0.219),
                (-0.248, 0.219),
                (0., 0.),
            ]
            .into_iter()
            .enumerate()
            {
                if (bits >> a) & 1 == 0 {
                    continue;
                }
                let dim = if u == 0. {
                    vec3(0.01, 0.112, 0.513)
                } else {
                    vec3(0.01, 0.413, 0.114)
                };
                self.block(IVORY, label(v, z + u) + face * 0.004, dim * h);
            }
        }
        for (a, b) in [
            ((0.44, -0.758), (0., -1.039)),
            ((0., -1.039), (0., -0.662)),
            ((0., -0.662), (-0.45, -0.961)),
        ] {
            self.tube(
                BLUE,
                label(a.0, a.1) + face * 0.017,
                label(b.0, b.1) + face * 0.017,
                0.063 * h,
            );
        }
    }

    pub(super) fn rear_markers(&mut self, p: Vec3) {
        let s = p.x.signum();
        self.face(INK, p, vec3(0.457, 0.204, 0.086), 0.045);
        for (i, f) in [BRAKE, TAIL, signal(s), REVERSE].into_iter().enumerate() {
            let lens = p + vec3((i as f32 - 1.5) * s * 0.105, 0., 0.049);
            self.face(f, lens, vec3(0.091, 0.123, 0.027), 0.014);
        }
    }
}
