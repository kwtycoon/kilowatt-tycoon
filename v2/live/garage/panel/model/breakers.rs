//! All the breaker frames share the same pivot and tag eye, so the
//! player's fingers, lock and switch travel together at every panel scale.
use super::*;

const GRAPHITE: u32 = 0x18222a;
const POCKET: u32 = 0x091016;
const MARK: u32 = 0x7ffff0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) enum HandleType {
    Pedestal,
    Compact,
    Standard,
    Medium,
    Heavy,
    Cell,
    Row,
    Main,
}

impl HandleType {
    #[cfg(test)]
    pub(in super::super) const ALL: [Self; 8] = [
        Self::Pedestal,
        Self::Compact,
        Self::Standard,
        Self::Medium,
        Self::Heavy,
        Self::Cell,
        Self::Row,
        Self::Main,
    ];

    fn for_circuit(c: Circuit, device: Breaker) -> Self {
        match c {
            Circuit::Main => Self::Main,
            Circuit::Row(_) => Self::Row,
            _ => match device.amps {
                60 | 63 => Self::Pedestal,
                90 => Self::Compact,
                175 => Self::Standard,
                300 => Self::Medium,
                600 => Self::Heavy,
                2000 => Self::Cell,
                _ => unreachable!("missing installed branch frame"),
            },
        }
    }
}

fn legend(m: &mut Layers, c: Circuit, number: Option<usize>, device: Breaker) {
    let cap = vec3(0., 0.149, -0.029);
    m.enamel.plate(
        cap - Vec3::Z * 0.012,
        vec3(0.341, 0.112, 0.014),
        0.004,
        POCKET,
    );
    let frame = match c {
        Circuit::Main => 0xd39c3e,
        Circuit::Row(_) => 0x636f72,
        _ => 0x34424d,
    };
    m.enamel.plate(
        cap - Vec3::Z * 0.005,
        vec3(0.333, 0.106, 0.015),
        0.006,
        frame,
    );
    let label = cap + Vec3::Z * 0.011;
    m.enamel.plate(
        cap + Vec3::Z * 0.004,
        vec3(0.311, 0.098, 0.010),
        0.004,
        GRAPHITE,
    );
    ratings::id(&mut m.ink, label - Vec3::X * 0.072, 0.139, c, number);
    ratings::supply(&mut m.ink, label + Vec3::X * 0.073, 0.133, device);
    // Metal clips retain the printed strip. The light guide below it is
    // normally dark and traces the selected circuit during maintenance.
    for side in [-1., 1.] {
        m.steel.plate(
            cap + vec3(side * 0.15, 0., 0.011),
            vec3(0.009, 0.074, 0.012),
            0.003,
            0x92a6ad,
        );
    }
    m.enamel.plate(
        vec3(0., 0.091, -0.009),
        vec3(0.301, 0.014, 0.01),
        0.003,
        SEAL,
    );
}

pub(in super::super) fn branch(
    m: &mut Layers,
    c: Circuit,
    number: Option<usize>,
    device: Breaker,
) -> HandleType {
    use HandleType::*;
    let kind = HandleType::for_circuit(c, device);
    let cell = device.amps >= 1600;
    let (rim, case, width, lateral, badge) = match kind {
        Pedestal => (0x237776, 0xe3dfc9, 0.153, 0.056, 0),
        Compact => (0x839495, 0x556e7a, 0.185, 0.063, 1),
        Standard => (0x778a90, 0x435461, 0.236, 0.071, 2),
        Medium => (0x364652, 0xb6c2c2, 0.303, 0.076, 3),
        Heavy => (0x79939f, 0x2e444e, 0.340, 0.081, 4),
        Cell => (0xc07632, 0x212f3a, 0.345, 0.087, 5),
        Row => (0x8e6d3d, 0x3f5158, 0.328, 0.076, 6),
        Main => (0xe9ad44, 0x23313d, 0.343, 0.088, 7),
    };
    let p = &mut m.enamel;
    // Each megawatt device is a full compartment with a steel perimeter,
    // individual door hinge pins and a recessed rating strip.
    if kind == Cell {
        let center = vec3(0., 0.032, -0.048);
        p.plate(center, vec3(0.37, 0.361, 0.033), 0.008, SEAL);
        for side in [-1., 1.] {
            let rail = center + vec3(0.176 * side, 0., 0.028);
            m.steel
                .plate(rail, vec3(0.014, 0.344, 0.042), 0.004, 0x819398);
            m.steel.plate(
                center + vec3(0., 0.175 * side, 0.030),
                vec3(0.355, 0.009, 0.031),
                0.003,
                0x819398,
            );
            for y in [0.140, -0.135] {
                let latch = rail + vec3(0., y, 0.021);
                p.plate(latch, vec3(0.016, 0.036, 0.019), 0.004, GRAPHITE);
                m.steel.screw(latch + Vec3::Z * 0.011, 0.005);
            }
        }
    }
    // The cover nests over the rear moulding, with a dark reveal on all sides.
    p.plate(
        vec3(0., -0.018, -0.041),
        vec3(0.364, 0.224, 0.018),
        0.006,
        POCKET,
    );
    p.plate(
        vec3(0., -0.018, -0.031),
        vec3(0.356, 0.216, 0.024),
        0.008,
        if cell { rim } else { 0x51616b },
    );
    // Smaller devices sit in a flush escutcheon. Keep the common pilot
    // and the ON/OFF legend on the two cheeks of that escutcheon.
    p.plate(
        vec3(0., -0.014, -0.022),
        vec3(0.347, 0.195, 0.013),
        0.005,
        if cell { EDGE } else { 0x96a4a4 },
    );
    p.plate(
        vec3(0., -0.01, -0.016),
        vec3(width + 0.008, 0.194, 0.016),
        0.006,
        rim,
    );
    if kind == Pedestal {
        for side in [-1., 1.] {
            p.plate(
                vec3(side * width * 0.25, -0.009, -0.009),
                vec3(width * 0.5 - 0.003, 0.186, 0.023),
                0.004,
                case,
            );
        }
    } else {
        p.plate(
            vec3(0., -0.012, -0.012),
            vec3(width, 0.18, 0.018),
            0.007,
            case,
        );
    }
    if cell {
        // Captive drawer rails, latch pins and a recessed trip release.
        for side in [-1., 1.] {
            let rail = vec3(0.167 * side, -0.012, 0.004);
            m.steel
                .plate(rail, vec3(0.012, 0.178, 0.025), 0.004, 0x9badae);
            for end in [-1., 1.] {
                p.plate(
                    rail + Vec3::Y * (end * 0.065),
                    vec3(0.016, 0.023, 0.033),
                    0.004,
                    GRAPHITE,
                );
            }
        }
    }
    p.plate(
        vec3(0., -0.002, -0.006),
        vec3(2. * lateral + 0.013, 0.174, 0.018),
        0.005,
        EDGE,
    );
    p.plate(
        vec3(0., -0.002, 0.0005),
        vec3(2. * lateral, 0.164, 0.013),
        0.005,
        POCKET,
    );
    for sign in [-1., 1.] {
        p.plate(
            vec3(sign * (lateral - 0.007), 0., 0.006),
            vec3(0.012, 0.148, 0.024),
            0.005,
            0x56636a,
        );
        for side in [-1., 1.] {
            let pos = vec3(side * 0.15, sign * 0.069, -0.003);
            p.disc(pos, 0.010, 0.005, 0x465258);
            m.steel.screw(pos + Vec3::Z * 0.003, 0.0075);
        }
    }
    m.steel.rod(
        vec3(-lateral, 0., 0.01),
        vec3(lateral, 0., 0.01),
        0.014,
        0x9ca8aa,
    );
    // Insulating bellows over the pivot. Two dark shoulders carry
    // the through-pin, with visible captive retainers on the larger levers.
    for side in [-1., 1.] {
        p.rod(
            vec3(0.046 * side, 0., 0.009),
            vec3((lateral - 0.009) * side, 0., 0.009),
            0.018,
            0x273239,
        );
        for j in 0..3 {
            let y = side * (0.036 + j as f32 * 0.015);
            p.plate(
                vec3(0., y, 0.007),
                vec3(2. * lateral - 0.041, 0.005, 0.005),
                0.002,
                0x222e35,
            );
        }
    }
    let left = -lateral - 0.037;
    p.plate(
        vec3(left, 0., -0.003),
        vec3(0.069, 0.152, 0.013),
        0.006,
        SLATE,
    );
    for (s, x) in [(1., 1792), (-1., 1920)] {
        m.ink.label(
            vec3(left, s * 0.037, 0.004),
            Vec2::splat(0.055),
            false,
            [x, 512, 128, 128],
        );
    }
    let lamp = vec3(0.116, 0., 0.);
    p.disc(lamp, 0.037, 0.012, GRAPHITE);
    m.steel.disc(lamp + Vec3::Z * 0.006, 0.033, 0.014, CHROME);
    p.disc(lamp + Vec3::Z * 0.012, 0.028, 0.008, POCKET);
    p.disc(lamp + Vec3::Z * 0.016, 0.024, 0.006, 0x201c19);
    m.steel
        .disc(lamp + vec3(-0.008, 0.010, 0.019), 0.004, 0.002, 0x71675c);
    // Long rectangular activity window; physically distinct from the pilot.
    p.plate(
        lamp - Vec3::Y * 0.056,
        vec3(0.060, 0.016, 0.014),
        0.003,
        SEAL,
    );
    for j in -2..=2 {
        p.block(
            [0.116 + 0.009 * j as f32, 0.057, -0.005],
            [0.005, 0.016, 0.005],
            GRAPHITE,
        );
    }
    let strip = vec3(0., -0.114, -0.002);
    p.plate(
        strip - Vec3::Z * 0.011,
        vec3(0.339, 0.051, 0.020),
        0.004,
        GRAPHITE,
    );
    let badge_rect = if kind == Cell {
        [1536, 2576, 512, 160]
    } else {
        [badge * 256, 2480, 256, 96]
    };
    m.ink.label(
        strip - Vec3::X * 0.086,
        vec2(0.138, 0.041),
        false,
        badge_rect,
    );
    let right = strip + Vec3::X * 0.074;
    let protection = match device.zone {
        Zone::Pier => Some([0, 2384, 384, 96]),
        Zone::Shore => Some([384, 2384, 384, 96]),
        Zone::ShoreAndPier => Some([768, 2384, 384, 96]),
        Zone::Land if device.amps >= 600 => Some([1024, 2576, 512, 160]),
        Zone::Land => None,
    };
    if let Some(rect) = protection {
        m.ink.label(right, vec2(0.149, 0.042), false, rect);
    } else {
        for i in -3..=3 {
            p.plate(
                right + Vec3::X * (i as f32 * 0.019),
                vec3(0.009, 0.023, 0.006),
                0.002,
                POCKET,
            );
        }
    }
    legend(m, c, number, device);
    kind
}

pub(in super::super) fn lever(kind: HandleType) -> Layers {
    let (body, face, rib, width) = match kind {
        HandleType::Main => (0x161b22, 0xf6f2df, 0xfffae7, 0.146),
        HandleType::Row => (0x7b4412, 0xffad24, 0xffd678, 0.132),
        HandleType::Pedestal => (0x15555a, 0x00aa99, 0x8ffce0, 0.085),
        HandleType::Compact => (0x731618, 0xd93728, 0xff7050, 0.086),
        HandleType::Standard => (0x911d11, 0xe63420, 0xff7050, 0.106),
        HandleType::Medium => (0x122f4b, 0x1376b4, 0x6eccfc, 0.115),
        HandleType::Heavy => (0x181f28, 0x33434f, 0x9daeb3, 0.125),
        HandleType::Cell => (0x76371b, 0xf3641f, 0xffce81, 0.145),
    };
    let mut m = Layers::default();
    let center = GRIP - Vec3::X * GRIP.x;
    if matches!(
        kind,
        HandleType::Compact | HandleType::Standard | HandleType::Medium
    ) {
        m.enamel
            .plate(vec3(0., 0., 0.038), vec3(0.065, 0.035, 0.078), 0.008, body);
    } else {
        // Common tie on the AC pair and through-pin on the reinforced forks.
        let half = width * 0.283;
        for side in [-1., 1.] {
            m.enamel.plate(
                vec3(side * half, 0., 0.037),
                vec3(0.026, 0.043, 0.079),
                0.006,
                body,
            );
            m.steel.plate(
                vec3(side * half, 0.021, 0.039),
                vec3(0.012, 0.005, 0.054),
                0.002,
                0x9caaa8,
            );
        }
        m.steel
            .rod(vec3(-half, 0., 0.053), vec3(half, 0., 0.053), 0.006, CHROME);
    }
    m.enamel.plate(
        center - Vec3::Z * 0.016,
        vec3(width + 0.004, 0.052, 0.027),
        0.008,
        body,
    );
    m.enamel.plate(
        center - Vec3::Z * 0.006,
        vec3(width, 0.046, 0.027),
        0.009,
        face,
    );
    let count = if kind == HandleType::Main { 6 } else { 4 };
    for j in -count..=count {
        m.enamel.plate(
            center
                + vec3(
                    j as f32 * (width - 0.022) / (2 * count) as f32,
                    0.004,
                    0.008,
                ),
            vec3(0.005, 0.022, 0.004),
            0.0018,
            rib,
        );
    }
    if matches!(kind, HandleType::Main | HandleType::Cell) {
        for side in [-1., 1.] {
            m.enamel.plate(
                center + vec3(side * 0.061, 0., 0.004),
                vec3(0.009, 0.043, 0.012),
                0.003,
                0x26343b,
            );
        }
    }
    // A rolled metal eye with a dark bore immediately in front of the face.
    m.steel.disc(EYE, 0.012, 0.009, CHROME);
    m.enamel.disc(EYE + Vec3::Z * 0.004, 0.006, 0.002, SEAL);
    m
}

pub(in super::super) fn lamp() -> Layers {
    let mut m = Layers::default();
    // Domed indicator with a warm rim and a concentrated filament.
    // One indexed lens replaces the stack of flat coloured cylinders.
    let center = vec3(0.116, 0., 0.019);
    let mut glass = Sphere::new(1.).mesh().uv(24, 12);
    let vertices = glass
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let colors = vertices
        .iter()
        .map(|&[x, y, z]| {
            let glow = z.max(0.);
            let glint = (1. - ((x + 0.35).powi(2) + (y - 0.36).powi(2)) * 14.)
                .clamp(0., 1.)
                .powi(2);
            [
                0.41 + 0.59 * glow.sqrt() + glint,
                0.06 + 0.70 * glow.powi(3) + 0.82 * glint,
                0.006 + 0.23 * glow.powi(4) + 0.82 * glint,
                1.,
            ]
        })
        .collect::<Vec<[f32; 4]>>();
    glass.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    glass.transform_by(Transform::from_translation(center).with_scale(vec3(0.024, 0.024, 0.010)));
    m.lit.0 = Some(glass);
    m
}

pub(in super::super) fn drawing() -> Layers {
    let mut m = Layers::default();
    m.lit.plate(
        vec3(0.116, -0.056, 0.008),
        vec3(0.054, 0.012, 0.004),
        0.002,
        0x47f7b7,
    );
    m
}

pub(in super::super) fn trace() -> Layers {
    let mut m = Layers::default();
    m.lit.plate(
        vec3(0., 0.091, -0.003),
        vec3(0.289, 0.010, 0.003),
        0.001,
        MARK,
    );
    m
}

pub(in super::super) fn outline() -> Layers {
    let mut m = Layers::default();
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let corner = vec3(x * 0.179, y * 0.109 - 0.014, -0.009);
            m.lit
                .rod(corner, corner - Vec3::Y * (y * 0.059), 0.0038, MARK);
            m.lit
                .rod(corner, corner - Vec3::X * (x * 0.046), 0.0038, MARK);
        }
    }
    m
}
