//! Sliding intake, folded fabric and the brush that clears it.
use super::*;
use Plane::{Front, Top};

fn fascia(l: Layout, g: &mut Group) {
    let k = l.k;
    let w = l.width - 0.045;
    let a = Vec3::ZERO;
    let p = &mut g.parts;
    p.steel
        .case(Front, a, vec3(w, 0.052 * k, 0.045 * k), 0.006, 0x96a1a4);
    p.rubber.case(
        Front,
        a + Vec3::Z * 0.023 * k,
        vec3(w - 0.013, 0.039 * k, 0.003 * k),
        0.002,
        0x253844,
    );
    // Folded pleats across the replaceable filter medium. Alternate
    // light and dark faces catch the inspection lamp as the camera orbits.
    for i in 0..46 {
        let pitch = (w - 0.042) / 46.;
        let dx = (i as f32 - 22.5) * pitch;
        let q = a + vec3(dx, 0., 0.0245 * k);
        let base = p.steel.offset();
        for (x, z, c) in [
            (-0.39, 0., 0x464e49),
            (-0.17, 0.005, 0xc2cabb),
            (0.17, 0.005, 0x99a899),
            (0.39, 0., 0x465654),
        ] {
            let norm = vec3(x, 0., 0.36).normalize();
            for y in [-0.017, 0.017] {
                p.steel
                    .vertex(q + vec3(x * pitch, y * k, z * k), norm, tint(c));
            }
        }
        for col in 0..3 {
            let j = base + col * 2;
            p.steel
                .indices
                .extend([j, j + 2, j + 1, j + 1, j + 2, j + 3]);
        }
    }
    for side in [-1_f32, 1.] {
        let clip = a + vec3(side * (w * 0.5 - 0.015), 0., 0.026 * k);
        p.steel
            .case(Front, clip, vec3(0.019, 0.043 * k, 0.008), 0.003, 0x93a4a7);
        p.steel.screw(Front, clip + Vec3::Z * 0.004, 0.006 * k);
    }
    p.rubber.case(
        Front,
        a + Vec3::Z * 0.045 * k,
        vec3(0.128, 0.046, 0.011) * k,
        0.004,
        0x1b2e36,
    );
    g.ink.decal(
        Front,
        a + Vec3::Z * 0.051 * k,
        0.097 * k,
        0.036 * k,
        [768, 192, 256, 96],
    );
    g.accent.case(
        Front,
        a + vec3(0., -0.022, 0.052) * k,
        vec3(0.116, 0.004, 0.002) * k,
        0.001,
        0xffffff,
    );
}

/// Keep the carriers below the fan guards. The folded steel rim and
/// the stops stay separate from the flexible filter medium.
pub(super) fn build(l: Layout, fixed: &mut Group, groups: &mut Vec<Group>) {
    let k = l.k;
    let mut carrier = Group::new(Joint::Filter, Some(Part::Filter));
    fascia(l, &mut carrier);
    let p = &mut carrier.parts;
    let width = (l.width - 0.045) / k;
    let v = |x, y, z| vec3(x, y, z) * k;
    let at = l.filter();
    fixed.parts.rubber.case(
        Front,
        at + v(0., 0., -0.221),
        v(width, 0.057, 0.028),
        0.004,
        0x17242d,
    );
    p.steel.case(
        Front,
        v(0., -0.002, -0.183),
        v(width, 0.033, 0.012),
        0.003,
        0x75868b,
    );
    p.rubber.case(
        Top,
        v(0., -0.018, -0.103),
        v(width - 0.009, 0.004, 0.163),
        0.001,
        0x1d2a32,
    );
    for side in [-1., 1.] {
        let x = side * (width * 0.5 - 0.009);
        fixed.parts.steel.case(
            Front,
            at + v(x + side * 0.012, 0., -0.106),
            v(0.005, 0.053, 0.217),
            0.001,
            0x80939a,
        );
        p.steel.case(
            Top,
            v(x, 0., -0.101),
            v(0.018, 0.036, 0.169),
            0.002,
            0xc0c9cb,
        );
        p.rubber.case(
            Top,
            v(x - side * 0.011, 0.012, -0.10),
            v(0.005, 0.011, 0.155),
            0.002,
            0x23313a,
        );
        for z in [-0.040, -0.167] {
            p.steel.screw(Top, v(x, 0.0182, z), 0.0047 * k);
        }
        p.steel.case(
            Front,
            v(side * 0.055, 0., 0.034),
            v(0.016, 0.036, 0.023),
            0.003,
            0x899fa5,
        );
        p.rubber.case(
            Front,
            v(side * 0.068, 0., 0.045),
            v(0.011, 0.042, 0.010),
            0.003,
            0xf2ac44,
        );
        for y in [-0.010, 0., 0.010] {
            detail::stamp(
                &mut p.steel,
                Front,
                v(side * 0.068, y, 0.0505),
                0.007 * k,
                0.0019 * k,
                0x5e4437,
            );
        }
    }
    let mut weave = Group::new(Joint::Element, Some(Part::FilterMedia));
    weave.parts.rubber = Loading::default().fold(l);
    let mut brush = Group::new(Joint::Brush, Some(Part::FilterMedia));
    brush.show = Show::Brushing;
    tool(&mut brush.parts.rubber);
    let mut dust = Group::new(Joint::Filter, None);
    dust.show = Show::Dust;
    dust.parts.glass = Puff {
        zone: 1,
        phase: 1,
        amount: 1,
    }
    .particles(l);
    groups.extend([carrier, weave, brush, dust]);
}

// Quantise only the renderer. A tap leaves untouched sections intact
// and the brush clears one fold at a time down to the embedded layer.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Loading {
    dust: [u8; 3],
    embedded: u8,
    cleared: u8,
}

const FOLDS: usize = 54;
impl Loading {
    pub fn from_pose(pose: &Pose) -> Self {
        Self {
            dust: pose
                .filter_dust
                .map(|v| (v.clamp(0., 1.) * 100.).round() as u8),
            embedded: (pose.embedded * 100.).round() as u8,
            cleared: (motion::ramp(pose.filter_sweep.unwrap_or(0.), 0.09, 0.91) * FOLDS as f32)
                .round() as u8,
        }
    }

    pub fn fold(self, l: Layout) -> Batch {
        let mut fabric = Batch::default();
        let k = l.k;
        let pitch = (l.width - 0.045 - 0.043 * k) / FOLDS as f32;
        let mut seed = 107_u32;
        let mut sample = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        let beige = tint(0xfff5d9);
        let soot = tint(0x452e1c);
        for i in 0..FOLDS {
            let at = (i as f32 - FOLDS as f32 * 0.5) * pitch;
            let unswept = i >= self.cleared as usize;
            let dust = if unswept {
                self.dust[3 * i / FOLDS]
            } else {
                self.embedded
            } as f32
                / 100.;
            let mote = dust.sqrt() * (0.80 + 0.29 * sample());
            let base = fabric.offset();
            // Raised crown between two sloping flanks, with dust
            // accumulating in the valleys and streaks under each fan.
            for (x, y, slope, light) in [
                (0., -0.010, -0.77, 0.33),
                (0.405, 0.013, -0.47, 0.95),
                (0.59, 0.013, 0.01, 1.),
                (1., -0.010, 0.78, 0.45),
            ] {
                for j in 0..=9 {
                    let u = j as f32 / 9.;
                    let d = (mote * (0.83 + 0.65 * sample()) * (1. - 0.40 * (2. * u - 1.).powi(2)))
                        .min(1.);
                    let c = beige.mix(&soot, d) * light;
                    fabric.vertex(
                        vec3(at + x * pitch, y * k, (-0.020 - 0.159 * u) * k),
                        vec3(slope, 0.68, 0.).normalize(),
                        c,
                    );
                }
            }
            for side in 0..3 {
                for j in 0..9 {
                    let a = base + side * 10 + j;
                    fabric
                        .indices
                        .extend([a, a + 10, a + 1, a + 1, a + 10, a + 11]);
                }
            }
            // Always advance the same sequence, even under clean folds.
            for _ in 0..9 {
                let u = sample();
                let z = sample() * 0.144 + 0.027;
                let size = (0.0007 + sample() * 0.0022) * k;
                let shade = if sample() > 0.7 { 0xb99460 } else { 0x534133 };
                if u < dust {
                    detail::stamp(
                        &mut fabric,
                        Top,
                        vec3(at + pitch * 0.5, 0.0132 * k, -z * k),
                        size,
                        size * 1.8,
                        shade,
                    );
                }
            }
        }
        fabric
    }
}

pub(super) fn brush_at(l: Layout, pose: &Pose) -> Vec3 {
    let t = pose.filter_sweep.unwrap_or(0.);
    let pass = motion::ramp(t, 0.09, 0.91);
    let lift = 1. - motion::ramp(t, 0., 0.09) + motion::ramp(t, 0.91, 1.);
    vec3(
        (pass - 0.5) * (l.width - 0.045 - 0.074 * l.k),
        (0.013 + 0.054 * lift) * l.k,
        -0.101 * l.k,
    )
}

fn tool(b: &mut Batch) {
    b.case(
        Top,
        vec3(0., 0.026, 0.),
        vec3(0.035, 0.019, 0.144),
        0.006,
        0xe09c43,
    );
    b.case(
        Top,
        vec3(0., 0.045, 0.),
        vec3(0.026, 0.022, 0.102),
        0.009,
        0x253944,
    );
    for i in -5_i32..=5 {
        let z = i as f32 * 0.012;
        b.case(
            Top,
            vec3(0., 0.008, z),
            vec3(0.028, 0.020, 0.010),
            0.002,
            0x584437,
        );
        if i.abs() <= 3 {
            detail::stamp(b, Top, vec3(0., 0.0564, z), 0.016, 0.002, 0x567582);
        }
    }
}

/// One transient mesh for the entire burst. Sample the accepted knock,
/// rather than starting an independent timer, so pause freezes it exactly.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Puff {
    zone: usize,
    phase: u8,
    amount: u8,
}

impl Puff {
    pub fn from_pose(p: &Pose) -> Option<Self> {
        p.knock.map(|(zone, t, amount)| Self {
            zone,
            phase: ((t - 0.26).clamp(0., 0.74) * 100.) as u8,
            amount: (amount.sqrt() * 100.) as u8,
        })
    }

    pub fn particles(self, l: Layout) -> Batch {
        let mut b = Batch::default();
        let mut seed = 1023_u32.wrapping_add(1357 * self.zone as u32);
        let mut rand = || {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 8) as f32 / 16777216.
        };
        let strength = self.amount as f32 * 0.01;
        let t = self.phase as f32 / 74.;
        let y = vec3(0., 0.26, -0.966).normalize();
        let n = Vec3::X.cross(y);
        let width = (l.width - 0.045 - 0.043 * l.k) / 3.;
        let gravity = Quat::from_rotation_x(-0.63) * Vec3::NEG_Y;
        let drift = 0.15 * (1. - self.zone as f32);
        for j in 0..(108 + 160 * self.amount as usize / 100) {
            let fog = j < 56;
            let dt = (t - 0.13 * rand()).max(0.) * 0.43;
            let offset = vec3(width * (rand() - 0.5), 0.004, (rand() - 0.5) * 0.14 * l.k);
            // The tray sits at an angle. Fine dust rides the air away
            // from the glove. Dense crumbs bounce out over the front lip.
            let velocity = if fog {
                vec3(
                    (rand() - 0.5) * 0.88 + drift,
                    0.42 + rand() * 0.58,
                    0.14 + rand() * 0.32,
                )
            } else {
                vec3(
                    (rand() - 0.5) * 1.12 + drift,
                    0.36 + rand() * 0.81,
                    0.24 + rand() * 0.52,
                )
            };
            let fall = if fog { 1.12 } else { 4.91 };
            let centre =
                l.section(self.zone) + offset + (dt * velocity + gravity * (fall * dt * dt)) * l.k;
            let size = if fog {
                (0.021 + 0.042 * rand()) * (0.54 + t * 1.85)
            } else {
                0.00075 + 0.0021 * rand()
            };
            let fade = motion::ramp(dt, 0., 0.020) * (1. - motion::ramp(t, 0.33, 1.));
            let alpha = fade * strength * if fog { 0.32 } else { 1.20 };
            let alpha = alpha.min(1.);
            let color = tint(if fog {
                0xcdab80
            } else if rand() < 0.41 {
                0xfed797
            } else {
                0x5c3d2d
            });
            let steps = if fog { 10 } else { 3 };
            let base = b.offset();
            b.vertex(centre, n, color);
            b.colors.last_mut().unwrap()[3] = alpha;
            let start = TAU * rand();
            for i in 0..steps {
                let (s, c) = (start + TAU * i as f32 / steps as f32).sin_cos();
                b.vertex(centre + size * l.k * (Vec3::X * c + y * s), n, color);
                b.colors.last_mut().unwrap()[3] = if fog { 0. } else { alpha };
                b.indices
                    .extend([base, base + 1 + i, base + 1 + (i + 1) % steps]);
            }
        }
        b
    }
}
