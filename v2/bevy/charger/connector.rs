//! A nominal round AC inlet and its two-pole extension share a mating axis.
//! The plug nose is local zero. +Z runs out towards the grip, Y points up.
use super::*;

#[derive(Clone, Copy)]
struct Plug {
    grip: Vec3,
    brace: Vec3,
    radius: f32,
    barrel: f32,
    cable: f32,
    accent: u32,
}

// A plug variant is used only for the removable head. Cabinet dimensions,
// suspension, the hand anchors and the cable path use the base model.
const NACS_NOSE: usize = 1 << 8;
pub(crate) fn plug_model(cabinet: usize, standard: ConnectorStandard) -> usize {
    match standard {
        ConnectorStandard::Nacs => cabinet | NACS_NOSE,
        ConnectorStandard::J1772 => 1,
        ConnectorStandard::Mcs => MCS,
        ConnectorStandard::Ccs1 => cabinet,
    }
}
fn is_nacs(model: usize) -> bool {
    model & NACS_NOSE != 0
}

fn design(model: usize) -> Plug {
    if is_nacs(model) {
        return Plug {
            accent: 0x23bfae,
            ..design(model & !NACS_NOSE)
        };
    }
    match model {
        1 => Plug {
            grip: vec3(0., -0.110, 0.145),
            brace: vec3(0., 0.003, 0.083),
            radius: 0.0195,
            barrel: 0.034,
            cable: 0.013,
            accent: 0x167679,
        },
        4 | MCS => Plug {
            grip: vec3(0., -0.132, 0.199),
            brace: vec3(0., 0., 0.110),
            radius: 0.023,
            barrel: 0.045,
            cable: if model == MCS { 0.027 } else { 0.023 },
            accent: if model == MCS { 0xf9a41e } else { RED },
        },
        _ => Plug {
            grip: vec3(0., -0.122, 0.177),
            brace: vec3(0., 0., 0.100),
            radius: 0.021,
            barrel: 0.040,
            cable: if model == 2 { 0.017 } else { 0.019 },
            accent: if model == 2 { 0xe69624 } else { 0x275990 },
        },
    }
}

pub(crate) fn dual(model: usize) -> bool {
    matches!(model, 2..=4)
}

pub(crate) fn side(model: usize, local_inlet: Vec3) -> f32 {
    if dual(model) && local_inlet.x < 0. {
        -1.
    } else {
        1.
    }
}

/// Both socket types accept the first 19 mm of the nose. A vehicle's
/// model scale never changes the size of the plug or its engagement depth.
pub(crate) fn seated(socket: Transform) -> Transform {
    Transform::from_translation(socket.translation - socket.rotation * Vec3::Z * NOSE_DEPTH)
        .with_rotation(socket.rotation)
}

pub(crate) fn holster(model: usize, side: f32) -> Transform {
    let s = size(model);
    Transform::from_xyz(
        side * (s.width * 0.5 + 0.047),
        s.grip + if model == 1 { 0.080 } else { 0.147 },
        -s.depth * 0.20,
    )
    .with_rotation(Quat::from_rotation_y(
        side * if model == MCS {
            FRAC_PI_2 - 0.21
        } else {
            FRAC_PI_2
        },
    ))
}

// Grip frame Y runs from little finger to index finger. Z faces the inlet.
// The support hand wraps the horizontal front barrel with its palm below it.
pub(crate) fn grip(model: usize) -> Transform {
    Transform::from_translation(design(model).grip).with_rotation(
        Quat::from_rotation_x(-12_f32.to_radians()) * Quat::from_rotation_y(2. * FRAC_PI_2),
    )
}

pub(crate) fn brace(model: usize) -> Transform {
    Transform::from_translation(design(model).brace)
        .with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
}

pub(crate) fn tail(model: usize) -> Vec3 {
    grip(model).transform_point(Vec3::NEG_Y * if model == 1 { 0.141 } else { 0.166 })
}

pub(crate) fn radius(model: usize) -> f32 {
    design(model).cable
}

pub(crate) fn anchor(model: usize, side: f32) -> Vec3 {
    let s = size(model);
    vec3(
        side * (s.width * 0.5 + 0.106),
        s.height - 0.233,
        s.depth * 0.34,
    )
}

pub(crate) fn handle_radius(model: usize) -> f32 {
    design(model).radius
}
pub(crate) fn barrel_radius(model: usize) -> f32 {
    design(model).barrel
}

const CHARCOAL: u32 = 0x14171c;
const SILVER: u32 = 0x989c9f;
pub(crate) const NODES: usize = 33;
pub(crate) const SUPPORT: usize = 11;

impl Parts {
    /// Small printed ID above each dual holster. In the cabinet frame
    /// A is on the driver's right when looking at the display.
    fn lead_badge(&mut self, seat: Transform, side: f32, plane: Plane) {
        let center = seat.transform_point(vec3(0., 0.137, -0.046));
        // An inset enamel plate needs only a front and a chamfer. Skip
        // the hidden rear fillets and use two flush, domed rivets.
        let normal = plane.map(0., 0., 1.);
        for (inset, z) in [(0., -0.001), (0.002, 0.0035)] {
            for (x, y) in [
                (0.052, 0.029),
                (0.043, 0.0375),
                (-0.043, 0.0375),
                (-0.052, 0.029),
                (-0.052, -0.029),
                (-0.043, -0.0375),
                (0.043, -0.0375),
                (0.052, -0.029),
            ] {
                let radial = vec2(x, y).normalize();
                let p = vec2(x, y) - radial * inset;
                let n = if z > 0. {
                    normal
                } else {
                    plane.map(radial.x, radial.y, 0.)
                };
                self.rubber
                    .vertex(center + plane.map(p.x, p.y, z), n, tint(CHARCOAL));
            }
        }
        self.rubber.join(8);
        self.rubber.cap(8);
        for dx in [-0.043, 0.043] {
            let origin = center + plane.map(dx, 0., 0.0035);
            let hub = self.steel.offset();
            self.steel
                .vertex(origin + normal * 0.001, normal, tint(ALLOY));
            for i in 0..8 {
                let (y, x) = ops::sin_cos(i as f32 * TAU / 8.);
                self.steel.vertex(
                    origin + plane.map(x, y, 0.) * 0.0033,
                    plane.map(x, y, 1.).normalize(),
                    tint(SILVER),
                );
                self.steel
                    .indices
                    .extend([hub, hub + i + 1, hub + (i + 1) % 8 + 1]);
            }
        }
        let mut ink = |stroke: &[(f32, f32)]| {
            for segment in stroke.windows(2) {
                let a = Vec2::from(segment[0]) * 0.001;
                let b = Vec2::from(segment[1]) * 0.001;
                let tangent = (b - a).normalize();
                let n = tangent.perp() * 0.0035;
                let (p, q) = (a - tangent * 0.0014, b + tangent * 0.0014);
                let start = self.enamel.offset();
                for v in [p - n, q - n, q + n, p + n] {
                    self.enamel.vertex(
                        center + plane.map(v.x, v.y, 0.00385),
                        plane.map(0., 0., 1.),
                        tint(IVORY),
                    );
                }
                self.enamel
                    .indices
                    .extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
            }
        };
        if side > 0. {
            ink(&[(-18., -23.), (-1., 22.), (1., 22.), (18., -23.)]);
            ink(&[(-12., -8.), (12., -8.)]);
        } else {
            ink(&[
                (-14., -23.),
                (-14., 22.),
                (5., 22.),
                (12., 19.),
                (15., 13.),
                (14., 7.),
                (9., 2.),
                (5., 1.),
                (-14., 1.),
            ]);
            ink(&[
                (5., 1.),
                (13., -2.),
                (16., -9.),
                (15., -16.),
                (11., -20.),
                (5., -22.),
                (-14., -22.),
            ]);
        }
    }

    /// Fixed portions only. Use the
    /// matching plug and loop meshes below, including when stored.
    pub(super) fn docks(&mut self, model: usize, leads: LeadSet) {
        for (i, side) in [1., -1.].into_iter().take(leads.count()).enumerate() {
            self.dock(model, side, leads.standard(i), leads.b.is_some());
        }
    }

    fn dock(&mut self, model: usize, side: f32, standard: ConnectorStandard, paired: bool) {
        let ac = model == 1;
        let plane = if side > 0. { Plane::Side } else { Plane::Left };
        let out = outlet(model) * vec3(side, 1., 1.);
        let p = |x, y, z| out + vec3(side * x, y, z);
        // Elbow and crimp on the low-profile payout reel.
        self.steel.case(
            plane,
            p(-0.043, 0.072, 0.),
            vec3(0.042, 0.14, 0.112),
            0.042,
            SILVER,
        );
        self.rubber.case(
            plane,
            p(-0.026, 0.072, 0.),
            vec3(0.038, 0.123, 0.099),
            0.04,
            BLACK,
        );
        self.rubber.tube(
            &[
                (p(-0.036, 0.072, 0.), 0.04),
                (p(-0.012, 0.072, 0.), 0.041),
                (p(0., 0.046, 0.), 0.033),
                (p(0., 0.002, 0.), 0.027),
            ],
            RUBBER,
        );
        self.steel
            .tube(&[(p(0., 0.015, 0.), 0.031), (out, 0.031)], 0x838584);
        self.rubber.tube(
            &[
                (p(0., 0.007, 0.), 0.024),
                (p(0., -0.01, 0.), radius(model) + 0.002),
            ],
            BLACK,
        );

        // The plug seats against a compression ring 19 mm behind its nose.
        let seat = holster(model, side);
        if paired {
            self.lead_badge(seat, side, plane);
        }
        let m = |x, y, z| seat.transform_point(vec3(x, y, z));
        let compact = matches!(standard, ConnectorStandard::J1772 | ConnectorStandard::Nacs);
        let dy = if compact { 0. } else { -0.024 };
        let h = if ac { 0.161 } else { 0.218 };
        self.steel.case(
            plane,
            m(0., dy, -0.022),
            vec3(0.048, h, 0.153),
            0.042,
            ALLOY,
        );
        self.rubber.case(
            plane,
            m(0., dy, 0.002),
            vec3(0.026, h - 0.012, 0.139),
            0.038,
            BLACK,
        );
        let height = if compact { 0.088 } else { 0.141 };
        self.rubber.case(
            plane,
            m(0., dy, 0.010),
            vec3(0.01, height, 0.094),
            0.043,
            0x080a0d,
        );
        // The weather seal remains on the empty holster when the driver
        // takes the connector. A hollow lip leaves the dark socket visible.
        self.rubber.dock_seal(seat, standard);
        for i in [-1., 1.] {
            self.steel
                .screw(plane, m(i * 0.046, dy + h * 0.33, 0.015), 0.0061);
            self.rubber.case(
                plane,
                m(i * 0.057, dy - 0.015, 0.028),
                vec3(0.049, height * 0.68, 0.019),
                0.009,
                0x323338,
            );
        }
        if !ac {
            // The upper retractor is set ahead of the plug so the support
            // wire cannot drag across the release paddle during extraction.
            let at = anchor(model, side);
            let q = |dx, dy, dz| at + vec3(side * dx, dy, dz);
            self.steel.case(
                plane,
                q(-0.091, 0.043, -0.022),
                vec3(0.067, 0.147, 0.154),
                0.029,
                SILVER,
            );
            self.rubber.case(
                plane,
                q(-0.042, 0.052, 0.),
                vec3(0.154, 0.106, 0.101),
                0.036,
                CHARCOAL,
            );
            self.enamel.case(
                plane,
                q(-0.047, 0.063, 0.),
                vec3(0.16, 0.106, 0.118),
                0.044,
                IVORY,
            );
            self.steel.case(
                plane,
                q(0.033, 0.061, 0.),
                vec3(0.009, 0.071, 0.072),
                0.032,
                0x484c4c,
            );
            self.steel.screw(plane, q(0.039, 0.061, 0.), 0.012);
            self.steel
                .tube(&[(q(0., 0.018, 0.), 0.021), (at, 0.019)], 0x847967);
        }
    }
}

impl Batch {
    // The empty holster has one continuous rim, including around both
    // sections of a CCS1 nose. Reuse the support points of the mating faces.
    fn dock_seal(&mut self, seat: Transform, standard: ConnectorStandard) {
        use ConnectorStandard::*;
        let clearance = match standard {
            J1772 => 0.034,
            Ccs1 => 0.037,
            Nacs => 0.016,
            Mcs => 0.023,
        };
        let profile = [(0.013, 0.010), (0.018, 0.008), (0.019, 0.001), (0.013, 0.)];
        const STEPS: u32 = 24;
        for (i, &(z, r)) in profile.iter().enumerate() {
            let a = profile[i.saturating_sub(1)];
            let b = profile[(i + 1).min(profile.len() - 1)];
            let slope = vec2(b.0 - a.0, b.1 - a.1).normalize();
            for j in 0..STEPS {
                let (y, x) = ops::sin_cos(TAU * (j as f32 + 0.5) / STEPS as f32);
                let normal = vec2(x, y);
                let corner = match standard {
                    J1772 => Vec2::ZERO,
                    Ccs1 => normal.signum() * vec2(0.0065, 0.022) - vec2(0., 0.025),
                    Nacs => nacs_corner(normal),
                    Mcs => mcs_corner(normal),
                };
                let p = (corner + normal * (clearance + r)).extend(z);
                let n = (normal * slope.x).extend(-slope.y);
                self.vertex(seat.transform_point(p), seat.rotation * n, tint(0x45484b));
            }
            if i > 0 {
                self.join(STEPS);
            }
        }
    }

    // End faces are flat. Splitting the normals at the rim prevents a
    // machined shaft or ferrule from shading like a rounded button.
    pub(super) fn turned(&mut self, origin: Vec3, axis: Vec3, profile: &[(f32, f32)], color: u32) {
        let first = self.offset();
        self.bore(origin, axis, profile, color);
        let steps = (self.offset() - first) / profile.len() as u32;
        let last = self.offset() - steps;
        for (ring, normal) in [(first, -axis), (last, axis)] {
            let at = self.offset();
            for j in 0..steps {
                let p = Vec3::from_array(self.positions[(ring + j) as usize]);
                self.vertex(p, normal, tint(color));
            }
            if ring == first {
                for j in 1..steps - 1 {
                    self.indices.extend([at, at + j + 1, at + j]);
                }
            } else {
                self.cap(steps);
            }
        }
    }

    // Turn a profile about an arbitrary axis. Reversing the first section
    // of the profile carves a recess with inward-facing bore normals.
    pub(super) fn bore(&mut self, origin: Vec3, axis: Vec3, profile: &[(f32, f32)], color: u32) {
        let rgb = tint(color);
        let steps = if self.macro_lens {
            96
        } else if axis == Vec3::Z && profile[0].1 < 0.014 {
            24
        } else if profile[0].1 > 0.015 {
            20
        } else {
            12
        };
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        for (i, &(z, r)) in profile.iter().enumerate() {
            let start = profile[i.saturating_sub(1)];
            let end = profile[(i + 1).min(profile.len() - 1)];
            let slope = vec2(end.0 - start.0, end.1 - start.1).normalize();
            for j in 0..steps {
                let (s, c) = ops::sin_cos(TAU * j as f32 / steps as f32);
                let radial = u * c + v * s;
                self.vertex(
                    origin + axis * z + radial * r,
                    radial * slope.x - axis * slope.y,
                    rgb,
                );
            }
            if i > 0 {
                self.join(steps);
            }
        }
    }
}

/// X, Y, nominal radius (metres). Inlet and plug share +Z outward from
/// the vehicle. L2/N, L1, PE, CP, CS, DC negative and DC positive.
pub(crate) const PINS: [(f32, f32, f32); 7] = [
    (-0.013, 0.009, 0.005),
    (0.013, 0.009, 0.005),
    (0., -0.015, 0.0045),
    (-0.017, -0.009, 0.0024),
    (0.017, -0.009, 0.0024),
    (-0.019, -0.064, 0.009),
    (0.019, -0.064, 0.009),
];

// Coordinates face the vehicle, so the plug seen head-on is mirrored.
// Use the same spring stock in each wear slot across the service bench.
pub(crate) const MCS_PINS: [(f32, f32, f32); 7] = [
    (-0.009, -0.019, PINS[0].2),
    (0.009, -0.019, PINS[1].2),
    (0., -0.051, PINS[2].2),
    (-0.015, -0.034, PINS[3].2),
    (0.015, -0.034, PINS[4].2),
    (-0.025, 0.009, PINS[5].2),
    (0.025, 0.009, PINS[6].2),
];

pub(crate) const NACS_PINS: [(f32, f32, f32); 7] = [
    (-0.012, 0.007, PINS[0].2),
    (0.012, 0.007, PINS[1].2),
    (0., -0.017, PINS[2].2),
    (-0.0105, -0.009, PINS[3].2),
    (0.0105, -0.009, PINS[4].2),
    (0., 0., 0.),
    (0., 0., 0.),
];

pub(crate) fn nacs_corner(normal: Vec2) -> Vec2 {
    [vec2(-0.012, 0.007), vec2(0.012, 0.007), vec2(0., -0.014)]
        .into_iter()
        .max_by(|a, b| normal.dot(*a).total_cmp(&normal.dot(*b)))
        .unwrap()
}

/// Support point of the rounded triangle shared by the nose and inlet.
pub(crate) fn mcs_corner(normal: Vec2) -> Vec2 {
    [vec2(-0.028, 0.010), vec2(0.028, 0.010), vec2(0., -0.046)]
        .into_iter()
        .max_by(|a, b| normal.dot(*a).total_cmp(&normal.dot(*b)))
        .unwrap()
}

pub(crate) fn pins(model: usize) -> &'static [(f32, f32, f32); 7] {
    if is_nacs(model) {
        &NACS_PINS
    } else if model == MCS {
        &MCS_PINS
    } else {
        &PINS
    }
}

fn plug_standard(model: usize) -> ConnectorStandard {
    match model {
        _ if is_nacs(model) => ConnectorStandard::Nacs,
        1 => ConnectorStandard::J1772,
        MCS => ConnectorStandard::Mcs,
        _ => ConnectorStandard::Ccs1,
    }
}

pub(crate) fn used_pins(model: usize) -> std::ops::Range<usize> {
    plug_standard(model).terminals()
}

// The inlet and the spring cutaway use the same turned shoulder. Each
// point is (distance behind the tip, fraction of the shank radius).
pub(crate) const PIN_RATIO: f32 = 0.836;
pub(crate) const PIN_BEVEL: [(f32, f32); 4] = [
    (0.00200, 0.913),
    (0.00204, 0.949),
    (0.00226, 0.983),
    (0.00255, 1.000),
];
const NOSE_DEPTH: f32 = 0.019;
pub(crate) const WELL_DEPTH: f32 = 0.0168;

/// Overlap at full insertion in the game model. Stagger the earth and
/// control pilot far enough to keep the make/break order even when one
/// sleeve is new and another is worn. All tips clear the bore floor.
pub(crate) const fn pin_reach(i: usize) -> f32 {
    match i {
        2 => 0.01525, // PE is first to mate and last to leave.
        3 => 0.01215, // CP is last to mate and first to leave.
        _ => 0.01370,
    }
}

pub(crate) const fn pin_tip_z(i: usize) -> f32 {
    pin_reach(i) - NOSE_DEPTH
}
#[allow(
    unused_imports,
    reason = "only the interactive cutaway needs the radial profile"
)]
pub(crate) use contacts::SPRING_ROWS;

#[path = "contacts.rs"]
mod contacts;

pub(crate) fn finishes() -> [StandardMaterial; 3] {
    [
        StandardMaterial {
            perceptual_roughness: 0.52,
            reflectance: 0.34,
            ..default()
        },
        StandardMaterial {
            perceptual_roughness: 0.316,
            clearcoat: 0.48,
            clearcoat_perceptual_roughness: 0.17,
            ..default()
        },
        StandardMaterial {
            metallic: 0.77,
            perceptual_roughness: 0.24,
            ..default()
        },
    ]
}

// The front barrel, formed elbow and rear grip are tangent at both
// joints. Preserve the exact hand contact frame for every handle size.
struct Bend {
    start: Vec3,
    radius: f32,
    top: f32,
}
const SWEEP: f32 = 78. * std::f32::consts::PI / 180.;

impl Bend {
    fn new(model: usize) -> Self {
        let plug = design(model);
        let radius = plug.barrel + 0.012;
        let axis = grip(model).rotation * Vec3::Y;
        let end_height = plug.brace.y - radius * (1. - SWEEP.cos());
        let top = (end_height - plug.grip.y) / axis.y;
        let z = (plug.grip + axis * top).z - radius * SWEEP.sin();
        Self {
            start: vec3(0., plug.brace.y, z),
            radius,
            top,
        }
    }

    fn at(&self, f: f32) -> Vec3 {
        let (s, c) = ops::sin_cos(f * SWEEP);
        self.start + vec3(0., self.radius * (c - 1.), self.radius * s)
    }

    fn shoulder(&self, model: usize, shell: &mut Batch, alloy: &mut Batch) {
        let style = design(model);
        let g = style.radius;
        let r = style.barrel;
        let radius = |t: f32| r + (g + 0.0055 - r) * t * t * (3. - 2. * t);
        let steps = if shell.macro_lens { 96 } else { 20 };
        let spans = if shell.macro_lens { 34 } else { 10 };
        let shade = match model {
            4 => RED,
            MCS => CHARCOAL,
            _ => IVORY,
        };
        let u = Vec3::Z.any_orthonormal_vector();
        let v = Vec3::Z.cross(u);
        let mut turn = |at: Vec3, angle: f32, rad: f32, rate: f32, paint: u32| {
            let rotation = Quat::from_rotation_x(angle);
            let tangent = rotation * Vec3::Z;
            for i in 0..steps {
                let (s, c) = ops::sin_cos(TAU * i as f32 / steps as f32);
                let offset = c * u + s * v;
                let normal = rotation * offset;
                let slope = 1. + offset.y * rad / self.radius;
                shell.vertex(
                    at + normal * rad,
                    (normal * slope - tangent * rate).normalize(),
                    tint(paint),
                );
            }
            shell.join(steps);
        };
        for i in 1..=spans {
            let t = i as f32 / spans as f32;
            let rate = (g + 0.0055 - r) * 6. * t * (1. - t) / (self.radius * SWEEP);
            turn(self.at(t), t * SWEEP, radius(t), rate, shade);
        }
        let axis = grip(model).rotation * Vec3::Y;
        for (y, dr, rate, color) in [
            ((self.top + 0.064) * 0.5, 0.0053, -0.04, shade),
            (0.064, 0.0049, -0.13, shade),
            (0.062, 0.0045, -0.38, shade),
            (0.061, 0.0036, -0.6, shade),
            (0.060, 0.0035, 0., CHARCOAL),
            (0.0595, 0.0043, 0.3, BLACK),
            (0.0575, 0.0043, 0., BLACK),
            (0.0565, 0.0034, -1., CHARCOAL),
            (0.0565, -0.001, -8., RUBBER),
        ] {
            turn(style.grip + axis * y, SWEEP, g + dr, rate, color);
        }
        let t = 0.42;
        for (sign, plane) in [(-1., Plane::Left), (1., Plane::Side)] {
            let p = self.at(t) + Vec3::X * sign * (radius(t) - 0.0014);
            alloy.screw(plane, p, 0.0078);
        }
    }
}

pub(crate) fn plug(model: usize) -> [Mesh; 3] {
    live_plug(model, [0; 7], 0)
}

/// The cable side of a cutaway. A round nose ends above the two DC
/// pins. The DC head has dielectric wells opposite the upper AC pins.
pub(crate) fn sample_contact(model: usize, index: usize, grade: u8) -> Vec<Mesh> {
    if (model == 1 || is_nacs(model)) && index >= 5 {
        return Vec::new();
    }
    contacts::section(index, grade, used_pins(model).contains(&index))
}

pub(crate) fn live_plug(model: usize, wear: [u8; 7], condition: u8) -> [Mesh; 3] {
    build(model, wear, condition, false)
}

pub(crate) fn worn_plug(model: usize, wear: [u8; 7], condition: u8) -> [Mesh; 3] {
    build(model, wear, condition, true)
}

fn build(model: usize, wear: [u8; 7], condition: u8, macro_lens: bool) -> [Mesh; 3] {
    use Plane::{Front, Top};
    let [mut rubber, mut shell, mut alloy] = std::array::from_fn(|_| Batch {
        macro_lens,
        ..default()
    });
    let Plug {
        grip: center,
        barrel: r,
        radius: g,
        cable,
        accent,
        ..
    } = design(model);
    let cabinet = model & !NACS_NOSE;
    let ac = cabinet == 1;
    let heavy = matches!(cabinet, 4 | MCS);
    let axis = grip(model).rotation * Vec3::Y;
    let dz = center.z - 0.016;
    contacts::build(&mut rubber, &mut alloy, model, wear, condition);
    rubber.turned(
        Vec3::ZERO,
        Vec3::Z,
        &[
            (0.019, 0.041),
            (0.022, 0.045),
            (0.031, 0.045),
            (0.034, 0.042),
        ],
        CHARCOAL,
    );
    if is_nacs(model) {
        rubber.turned(
            Vec3::ZERO,
            Vec3::Z,
            &[(0.0188, 0.028), (0.0188, 0.041), (0.020, 0.043)],
            BLACK,
        );
        shell.turned(
            Vec3::ZERO,
            Vec3::Z,
            &[
                (0.023, 0.0451),
                (0.024, 0.046),
                (0.028, 0.046),
                (0.029, 0.0451),
            ],
            accent,
        );
    } else if model == MCS {
        // Closed grab loop on the heavy coupler. Keep the inner space
        // clear around the pivoting trigger and the two hand anchors.
        rubber.tube(
            &[
                (vec3(0., -0.044, 0.046), 0.017),
                (vec3(0., -0.071, 0.057), 0.018),
                (vec3(0., -0.154, 0.093), 0.016),
                (vec3(0., -0.188, 0.118), 0.016),
                (vec3(0., -0.206, 0.152), 0.017),
                (vec3(0., -0.213, 0.184), 0.019),
            ],
            CHARCOAL,
        );
        // Flared guard and a yellow compression band behind the triangular nose.
        for (z, depth, colour) in [
            (0.026, 0.012, BLACK),
            (0.034, 0.005, accent),
            (0.041, 0.010, CHARCOAL),
        ] {
            rubber.case(
                Front,
                vec3(0., -0.016, z),
                vec3(0.114, 0.108, depth),
                0.036,
                colour,
            );
        }
    } else if !ac {
        // Two insulated high-current poles form the bottom of the combined nose.
        rubber.case(
            Front,
            vec3(0., -0.025, 0.028),
            vec3(0.094, 0.132, 0.018),
            0.037,
            BLACK,
        );
        shell.case(
            Front,
            vec3(0., -0.025, 0.0385),
            vec3(0.095, 0.126, 0.021),
            0.041,
            IVORY,
        );
        rubber.case(
            Front,
            vec3(0., -0.065, 0.055),
            vec3(0.079, 0.034, 0.032),
            0.016,
            CHARCOAL,
        );
        for sign in [-1., 1.] {
            alloy.screw(Front, vec3(sign * 0.026, -0.065, 0.071), 0.0051);
        }
    }
    let barrel = brace(model).translation;
    let centerline = vec3(0., barrel.y, 0.);
    let bend = Bend::new(model);
    shell.bore(
        centerline,
        Vec3::Z,
        &[
            (0.029, 0.039),
            (0.034, r + 0.005),
            (0.046, r + 0.005),
            (0.057, r),
            (bend.start.z, r),
        ],
        if heavy { 0x292c31 } else { IVORY },
    );
    bend.shoulder(model, &mut shell, &mut alloy);
    shell.turned(
        centerline,
        Vec3::Z,
        &[
            (0.049, r + 0.003),
            (0.0495, r + 0.004),
            (0.0505, r + 0.0052),
            (0.0515, r + 0.0052),
            (0.056, r + 0.003),
            (0.059, r),
        ],
        accent,
    );
    alloy.turned(
        centerline,
        Vec3::Z,
        &[
            (0.057, r + 0.002),
            (0.060, r + 0.002),
            (0.0604, r + 0.0017),
            (0.0607, r + 0.002),
            (0.0612, r + 0.002),
            (0.062, r + 0.0016),
            (0.063, r),
        ],
        SILVER,
    );
    for i in 0..3 {
        let at = bend.start.z - 0.003 - i as f32 * 0.0048;
        rubber.turned(
            centerline,
            Vec3::Z,
            &[(at, r), (at + 0.001, r + 0.0014), (at + 0.003, r)],
            CHARCOAL,
        );
    }
    // A fixed saddle for the rocker. The sprung thumb lever itself
    // moves about the steel pivot when the connector is released.
    rubber.case(
        Top,
        vec3(0., r - 0.005, dz - 0.019),
        vec3(0.035, 0.018, 0.062),
        0.010,
        CHARCOAL,
    );
    for (sign, plane) in [(-1., Plane::Left), (1., Plane::Side)] {
        let axle = vec3(sign * 0.0173, r - 0.004, dz - 0.004);
        alloy.screw(plane, axle, 0.0056);
    }
    // Heel flange, grip and cable relief retain independent surfaces.
    let on = |y: f32| center + axis * y;
    rubber.turned(
        center,
        axis,
        &[
            (-0.076, g + 0.004),
            (-0.059, g),
            (-0.031, g - 0.001),
            (0., g),
            (0.032, g - 0.001),
            (0.049, g),
            (0.066, g + 0.002),
        ],
        RUBBER,
    );
    rubber.case(
        Front,
        on(0.053) - Vec3::Z * g,
        vec3(g * 1.35, 0.034, 0.019),
        0.009,
        BLACK,
    );
    for i in 0..6 {
        let y = -0.056 + i as f32 * 0.013;
        rubber.turned(
            center,
            axis,
            &[
                (y, g - 0.001),
                (y + 0.001, g + 0.001),
                (y + 0.004, g - 0.001),
            ],
            CHARCOAL,
        );
    }
    shell.turned(
        center,
        axis,
        &[
            (-0.091, g),
            (-0.084, g + 0.006),
            (-0.071, g + 0.006),
            (-0.065, g + 0.002),
        ],
        accent,
    );
    alloy.turned(
        center,
        axis,
        &[
            (-0.095, g + 0.001),
            (-0.091, g + 0.003),
            (-0.086, g + 0.003),
        ],
        SILVER,
    );
    let end = tail(cabinet);
    let length = end.distance(center) - 0.09;
    rubber.turned(
        end,
        axis,
        &[
            (0., cable),
            (length - 0.007, g + 0.003),
            (length + 0.003, g + 0.002),
        ],
        BLACK,
    );
    for i in 0..5 {
        let t = (i as f32 + 1.) / 6.;
        let y = length * t;
        let rad = cable + (g + 0.003 - cable) * t;
        rubber.turned(
            end,
            axis,
            &[(y - 0.003, rad), (y, rad + 0.0027), (y + 0.003, rad)],
            0x38393d,
        );
    }
    contacts::weather(model, &mut shell, &mut rubber, condition);
    [rubber.finish(), shell.finish(), alloy.finish()]
}

// The rear pad and the front hook rotate together around the saddle pin.
// Keep the lift the same across short AC and long liquid-cooled handles.
pub(crate) fn latch(model: usize, amount: f32) -> Transform {
    let style = design(model);
    let rest = Vec3::Z * (style.grip.z + 0.001);
    let pivot = vec3(0., style.barrel - 0.004, style.grip.z - 0.020);
    let lift = (0.0049 / (pivot.z - 0.009)).asin();
    let rotation = Quat::from_rotation_x(amount.clamp(0., 1.) * lift);
    Transform::from_translation(pivot + rotation * (rest - pivot)).with_rotation(rotation)
}

/// Centre of the raised ribs on the back paddle, in the plug frame.
/// Both the tooth and the pressure point follow the same hinge.
pub(crate) fn release_pad(model: usize, amount: f32) -> Vec3 {
    latch(model, amount).transform_point(vec3(0., paddle_height(design(model)), 0.029))
}

fn paddle_height(style: Plug) -> f32 {
    style.grip.y + 0.071
}

/// The tooth drops behind the strike on the vehicle ring. The curved
/// stamped spine bridges the barrel, then widens into the thumb paddle.
fn latch_arm(part: &mut Batch, style: Plug) {
    let origin = style.grip.z + 0.001;
    let front = |y, z| vec3(0., y, z - origin);
    part.case(
        Plane::Side,
        front(0.04638, 0.0087),
        vec3(0.0116, 0.0064, 0.0066),
        0.0011,
        0x7e8589,
    );
    // Rounded bearing surface where the hook rides over the catch.
    part.case(
        Plane::Top,
        front(0.04336, 0.0092),
        vec3(0.0106, 0.00055, 0.0046),
        0.0006,
        SILVER,
    );
    let high = (style.barrel + 0.009).max(0.049);
    let palm = style.barrel + 0.009;
    let stock = [
        // Z, centre height, half width, half thickness
        (0.0065, 0.0480, 0.0052, 0.0009),
        (0.0071, 0.0483, 0.0058, 0.0016),
        (0.0120, 0.0485, 0.0061, 0.0017),
        (0.0190, 0.0485, 0.0065, 0.0017),
        (0.0270, high.lerp(0.0485, 0.68), 0.0076, 0.0021),
        (0.0340, high, 0.0085, 0.0026),
        (0.0540, high + 0.001, 0.009, 0.003),
        (0.0670, high + 0.001, 0.009, 0.003),
        (origin - 0.058, palm + 0.001, 0.010, 0.0033),
        (origin - 0.042, palm, 0.011, 0.0035),
    ];
    for (i, &(z, y, w, r)) in stock.iter().enumerate() {
        let a = stock[i.saturating_sub(1)];
        let b = stock[(i + 1).min(stock.len() - 1)];
        let slope = (b.1 - a.1) / (b.0 - a.0);
        for side in [1., -1.] {
            for j in 0..=6 {
                let (s, c) = (j as f32 * TAU / 12. - FRAC_PI_2).sin_cos();
                let p = front(y + side * r * s, z) + Vec3::X * side * (w - r + r * c);
                let n = vec3(c, s, -slope * s).normalize() * side;
                part.vertex(p, n, tint(if i < 4 { 0x888f94 } else { CHARCOAL }));
            }
        }
        if i == 0 {
            let start = part.offset() - 14;
            for j in 1..13 {
                part.indices.extend([start, start + j + 1, start + j]);
            }
        } else {
            part.join(14);
        }
    }
    part.cap(14);
}

pub(crate) fn rocker(model: usize) -> Mesh {
    let mut part = Batch {
        macro_lens: true,
        ..default()
    };
    let style = design(model);
    let h = style.barrel;
    let y = paddle_height(style) - 0.008;
    // MCS uses an inlet-side lock, with a release switch on the handle.
    if model != MCS && !is_nacs(model) {
        latch_arm(&mut part, style);
    }
    // Curved hinge spine and a broad ridged thumb pad.
    let a = vec3(0., h + 0.008, -0.011);
    let b = vec3(0., h + 0.008, 0.036);
    let c = vec3(0., h * 0.33, 0.046);
    let d = vec3(0., y, 0.019);
    let path = std::array::from_fn::<_, 25, _>(|i| {
        let t = i as f32 / 24.;
        let u = 1. - t;
        let p = a * u * u * u + b * 3. * u * u * t + c * 3. * u * t * t + d * t * t * t;
        (p, 0.009 + u * 0.002)
    });
    part.tube(&path, CHARCOAL);
    part.cap(36);
    part.case(
        Plane::Top,
        vec3(0., h + 0.009, -0.022),
        vec3(0.033, 0.013, 0.06),
        0.011,
        BLACK,
    );
    part.case(
        Plane::Top,
        vec3(0., h + 0.016, -0.022),
        vec3(0.025, 0.005, 0.045),
        0.009,
        style.accent,
    );
    part.case(
        Plane::Front,
        vec3(0., y + 0.008, 0.020),
        vec3(0.025, 0.033, 0.016),
        0.009,
        style.accent,
    );
    for i in -2..=2 {
        part.case(
            Plane::Front,
            vec3(0., y + 0.008 + i as f32 * 0.0045, 0.028),
            vec3(0.018, 0.002, 0.002),
            0.001,
            CHARCOAL,
        );
    }
    part.finish()
}

pub(crate) fn lamp(model: usize) -> Mesh {
    let mut part = Batch {
        macro_lens: true,
        ..default()
    };
    let r = barrel_radius(model);
    part.bore(
        vec3(0., design(model).brace.y, 0.),
        Vec3::Z,
        &[
            (0.054, r + 0.003),
            (0.055, r + 0.0048),
            (0.059, r + 0.0048),
            (0.060, r + 0.002),
        ],
        0xffffff,
    );
    part.finish()
}

pub(crate) fn lamps() -> [StandardMaterial; 4] {
    [
        (0xd6edff, 0.58),
        (0xffbf53, 3.2),
        (0x76efb6, 2.8),
        (0xfd4220, 3.4),
    ]
    .map(|(color, strength)| {
        let rgb = tint(color);
        StandardMaterial {
            base_color: Color::LinearRgba(rgb),
            emissive: rgb * strength,
            perceptual_roughness: 0.24,
            ..default()
        }
    })
}

/// Four constraints are common to both states: descending at the cabinet,
/// a free bight under gravity and the plug's actual exit axis at its boot.
pub(crate) fn retracted(model: usize, side: f32) -> [Vec3; NODES] {
    let seat = holster(model, side);
    let a = outlet(model) * vec3(side, 1., 1.);
    let d = seat.transform_point(tail(model));
    let h = if model == 1 { 0.193 } else { 0.235 };
    let bend = if model == 1 { 0.127 } else { 0.212 };
    let bottom = vec3((a.x + d.x) * 0.5, h, 0.);
    let along = (a - d).with_y(0.).normalize_or(Vec3::Z) * bend;
    std::array::from_fn(|i| {
        let f = i as f32 / (NODES - 1) as f32 * 2.;
        let (p, q, r, s, t) = if f <= 1. {
            (a, a - Vec3::Y * 0.46, bottom + along, bottom, f)
        } else {
            let up = seat.rotation * grip(model).rotation * Vec3::Y;
            (bottom, bottom - along, d - up * 0.42, d, f - 1.)
        };
        let u = 1. - t;
        let mut point = p * u * u * u + q * 3. * u * u * t + r * 3. * u * t * t + s * t * t * t;
        // The stiff jacket bows forward of the retractor line, leaving
        // separate paths for the two cords. Keep the saddle tangent fixed.
        if model != 1 && i < SUPPORT - 1 {
            let rise = (i as f32 / 3.).min(1.);
            let fall = (i as f32 - 3.).max(0.) / (SUPPORT - 4) as f32;
            let smooth = |v: f32| v * v * (3. - 2. * v);
            point.z += 0.083 * (smooth(rise) - smooth(fall));
        }
        point
    })
}

#[path = "connector/jacket.rs"]
mod jacket;
#[allow(unused_imports, reason = "the offline catalogue shows intact leads")]
pub(crate) use jacket::{Kerf, scored_wire, split_wire, suspended_wire};
#[allow(unused_imports, reason = "live lead material and clearance checks")]
pub(crate) use jacket::{jacket_material, wire_path};

/// Local to the head. Continue the service lead out of the macro frame
/// instead of showing the moulded boot cut off below the grip.
pub(crate) fn sample_cord(model: usize) -> Mesh {
    let down = grip(model).rotation * Vec3::NEG_Y;
    let a = tail(model);
    let b = a + down * 0.32;
    let c = a + vec3(-0.050, -0.58, 0.31);
    let d = a + vec3(-0.275, -0.92, 1.36);
    let line = std::array::from_fn(|i| {
        let t = (NODES - 1 - i) as f32 / (NODES - 1) as f32;
        let u = 1. - t;
        a * u * u * u + b * 3. * u * u * t + c * 3. * u * t * t + d * t * t * t
    });
    jacket::build(model, 1., &line, true)
}

pub(crate) fn wire(model: usize, side: f32, line: &[Vec3; NODES]) -> Mesh {
    jacket::build(model, side, line, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn check_mesh(mesh: Mesh) {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("missing normals");
        };
        assert_eq!(positions.len(), normals.len());
        assert!(positions.iter().all(|p| Vec3::from_array(*p).is_finite()));
        assert!(normals.iter().all(|p| Vec3::from_array(*p).is_normalized()));
        assert!(mesh.indices().unwrap().iter().all(|i| i < positions.len()));
    }

    #[test]
    fn holsters_have_one_matching_rim_per_installed_lead() {
        use ConnectorStandard::*;
        for standard in [J1772, Ccs1, Nacs, Mcs] {
            let mut seal = Batch::default();
            seal.dock_seal(Transform::IDENTITY, standard);
            let points = &seal.positions;
            let bottom = points.iter().map(|p| p[1]).reduce(f32::min).unwrap();
            let expected = match standard {
                J1772 => -0.044,
                Ccs1 => -0.094,
                Nacs => -0.040,
                Mcs => -0.079,
            };
            assert!((bottom - expected).abs() < 0.001, "{standard:?}: {bottom}");
            check_mesh(seal.finish());
        }
        for leads in [LeadSet::single(Ccs1), LeadSet::dual(Ccs1, Nacs)] {
            let mut parts = Parts::default();
            parts.docks(3, leads);
            let mut sides = [false; 2];
            for p in &parts.rubber.positions {
                sides[usize::from(p[0] < 0.)] = true;
            }
            assert_eq!(sides, [true, leads.b.is_some()]);
        }
    }

    #[test]
    fn cutaway_exposes_each_spring_at_the_mating_depth() {
        for (i, &(_, _, radius)) in PINS.iter().enumerate() {
            for grade in [0, 4] {
                let meshes = sample_contact(if i < 2 { 1 } else { 2 }, i, grade);
                assert_eq!(meshes.len(), 3);
                for (finish, mesh) in meshes.into_iter().enumerate() {
                    let points = mesh
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    assert!(!points.is_empty());
                    assert!(points.iter().all(|p| p[0] >= -1e-7), "uncut surface");
                    if finish == 2 {
                        assert!(
                            points.iter().any(|p| {
                                (p[2] - 0.0095).abs() < 1e-7
                                    && (p[0].hypot(p[1]) - radius * 0.837).abs() < 1e-7
                            }),
                            "lost spring pressure surface, contact {i}"
                        );
                        for p in points.iter().filter(|p| p[2] < 0.013) {
                            assert!(p[0].hypot(p[1]) >= radius * 0.836, "pin obstruction");
                        }
                    }
                    check_mesh(mesh);
                }
            }
        }
    }

    #[test]
    fn unmatched_positions_have_no_metal_sleeve_in_the_cutaway() {
        for i in [5, 6] {
            assert!(sample_contact(1, i, 0).is_empty());
        }
        for model in 2..=5 {
            for i in [0, 1] {
                let materials = sample_contact(model, i, 0);
                assert_eq!(materials.len(), 2, "expected polymer and seal only");
                let bore = materials[0]
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let floor = bore
                    .iter()
                    .filter(|p| p[0].hypot(p[1]) < PINS[i].2)
                    .map(|p| p[2])
                    .fold(f32::INFINITY, f32::min);
                assert!((floor - 0.0168).abs() < 1e-7 && floor > pin_reach(i));
                for mesh in materials {
                    check_mesh(mesh);
                }
            }
        }
    }

    #[test]
    fn parked_plug_meets_its_wire_and_has_valid_shading() {
        for model in 1..=MCS {
            for mesh in plug(model) {
                check_mesh(mesh);
            }
            for mesh in worn_plug(model, [0, 1, 2, 3, 4, 3, 4], 4) {
                check_mesh(mesh);
            }
            check_mesh(rocker(model));
            check_mesh(lamp(model));
            check_mesh(sample_cord(model));
            for sign in [1., -1.] {
                if !dual(model) && sign < 0. {
                    continue;
                }
                let stored = retracted(model, sign);
                assert_eq!(stored[0], outlet(model) * vec3(sign, 1., 1.));
                assert_eq!(
                    stored[NODES - 1],
                    holster(model, sign).transform_point(tail(model))
                );
                check_mesh(wire(model, sign, &stored));
            }
        }
    }
}
