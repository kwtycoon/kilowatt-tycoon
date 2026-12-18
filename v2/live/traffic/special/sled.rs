//! The same electric sled runs the circuit and visits the trail chargers.
//! In vehicle space -Z is forward. The cowl, bar pivot and running boards
//! share their dimensions with the rider and the opening inlet.
use super::super::bikes::Fork;
use super::*;

pub(in crate::live) const PORT: Vec3 = vec3(-0.342, 0.707, -0.495);
const TRACK_PITCH: f32 = 0.073;
const BELT: Finish = (0, 0x272935);
const HIDE: Finish = (0, 0x222836);
const ICE: Finish = (3, 0xb4edef);
const ORANGE: Finish = (3, 0xff5215);

#[derive(Resource, Default)]
pub(in crate::live) struct Library {
    hulls: [Model; 3],
    trim: Model,
    skis: Model,
    bars: Model,
    cleats: Model,
    carrier: Model,
    pairs: [Model; 2],
}

impl Library {
    pub(in crate::live) fn rack(
        &mut self,
        meshes: &mut Assets<Mesh>,
        parts: &Parts,
        p: &mut ChildSpawnerCommands,
    ) {
        self.crossbars(meshes, parts, p);
        for i in 0..2 {
            p.spawn((
                Transform::from_xyz((i as f32 - 0.5) * 0.476, 1.716, 0.113),
                Visibility::Inherited,
            ))
            .with_children(|mount| self.pair(meshes, parts, mount, i));
        }
    }

    pub(in crate::live) fn crossbars(
        &mut self,
        meshes: &mut Assets<Mesh>,
        parts: &Parts,
        p: &mut ChildSpawnerCommands,
    ) {
        if self.carrier.is_empty() {
            self.carrier = roof_rack().bake(meshes);
        }
        parts.draw(p, &self.carrier, &parts.stock[0]);
    }

    pub(in crate::live) fn pair(
        &mut self,
        meshes: &mut Assets<Mesh>,
        parts: &Parts,
        p: &mut ChildSpawnerCommands,
        i: usize,
    ) {
        if self.pairs[i].is_empty() {
            self.pairs[i] = skis([ORANGE, ICE][i]).bake(meshes);
        }
        parts.draw(p, &self.pairs[i], &parts.stock[0]);
    }

    pub(in crate::live) fn spawn(
        &mut self,
        meshes: &mut Assets<Mesh>,
        parts: &Parts,
        p: &mut ChildSpawnerCommands,
        livery: usize,
    ) {
        let tint = livery % self.hulls.len();
        if self.trim.is_empty() {
            self.trim = chassis().bake(meshes);
            self.skis = ski().bake(meshes);
            self.bars = controls().bake(meshes);
            self.cleats = cleats().bake(meshes);
        }
        if self.hulls[tint].is_empty() {
            self.hulls[tint] = body([ORANGE, (3, 0x00a7bc), (3, 0xc62248)][tint]).bake(meshes);
        }
        let draw = |p: &mut ChildSpawnerCommands, m: &Model| parts.draw(p, m, &parts.stock[0]);
        draw(p, &self.hulls[tint]);
        draw(p, &self.trim);
        // Separate kingpins keep the contact patches fixed through a turn.
        for side in SIDES {
            p.spawn((
                Fork,
                Transform::from_xyz(0.507 * side, 0., -0.805),
                Visibility::Inherited,
            ))
            .with_children(|shoe| draw(shoe, &self.skis));
        }
        p.spawn((
            Fork,
            Transform::from_xyz(0., 0., -0.397),
            Visibility::Inherited,
        ))
        .with_children(|bar| draw(bar, &self.bars));
        p.spawn((
            quarry::Run {
                side: 0.,
                pitch: TRACK_PITCH,
                top: false,
            },
            Transform::IDENTITY,
            Visibility::Inherited,
        ))
        .with_children(|belt| draw(belt, &self.cleats));
        parts.shadow(p, 1.52, 3.6, 0.14);
    }
}

fn body(color: Finish) -> Kit {
    let mut k = Kit::default();
    // The tunnel tapers to the rear grab rail. The front clamshell sits
    // over a contrasting black belly pan and a recessed cooling intake.
    k.body(
        color,
        &[
            (0.403, 0.403, -0.19, 1.415, 0.052),
            (0.467, 0.493, -0.23, 1.431, 0.058),
            (0.519, 0.486, -0.20, 1.386, 0.067),
            (0.551, 0.407, -0.18, 1.163, 0.063),
        ],
    );
    k.body(
        color,
        &[
            (0.396, 0.494, -1.091, 0.006, 0.116),
            (0.493, 0.695, -1.174, 0.011, 0.133),
            (0.556, 0.724, -1.191, -0.015, 0.14),
            (0.671, 0.644, -1.116, -0.076, 0.139),
            (0.824, 0.592, -0.934, -0.161, 0.132),
            (0.934, 0.435, -0.806, -0.324, 0.117),
            (0.972, 0.315, -0.674, -0.402, 0.108),
        ],
    );
    for s in SIDES {
        let v = |x, y, z| vec3(s * x, y, z);
        // Flat panels flanking the hood include a full-height CCS seat.
        k.side(
            color,
            v(0.304, 0.695, -0.495),
            vec3(0.076, 0.298, 0.465),
            0.047,
        );
        k.beam(
            IVORY,
            v(0.343, 0.82, -0.684),
            v(0.343, 0.574, -0.319),
            0.011,
            0.042,
        );
        k.beam(
            INK,
            v(0.345, 0.823, -0.612),
            v(0.345, 0.58, -0.253),
            0.009,
            0.027,
        );
        k.beam(
            ICE,
            v(0.343, 0.819, -0.576),
            v(0.343, 0.629, -0.276),
            0.007,
            0.009,
        );
        k.side(
            INK,
            v(0.34, 0.612, -0.821),
            vec3(0.031, 0.137, 0.167),
            0.029,
        );
        for j in 0..5 {
            let z = -0.9 + j as f32 * 0.029;
            k.beam(
                GRAPHITE,
                v(0.358, 0.554, z + 0.028),
                v(0.358, 0.666, z),
                0.008,
                0.013,
            );
        }
        k.beam(
            color,
            v(0.225, 0.64, 0.006),
            v(0.196, 0.546, 0.679),
            0.054,
            0.097,
        );
        k.beam(
            IVORY,
            v(0.248, 0.676, 0.002),
            v(0.219, 0.581, 0.649),
            0.012,
            0.014,
        );
        k.beam(
            RED,
            v(0.244, 0.465, 1.159),
            v(0.244, 0.465, 1.329),
            0.009,
            0.027,
        );
    }
    k
}

fn chassis() -> Kit {
    let mut k = Kit::default();
    k.body(
        INK,
        &[
            (0.173, 0.298, -0.662, 0.231, 0.07),
            (0.294, 0.455, -0.954, 0.178, 0.09),
            (0.426, 0.637, -1.138, 0.06, 0.11),
            (0.508, 0.691, -1.147, 0.01, 0.12),
        ],
    );
    k.body(
        HIDE,
        &[
            (0.524, 0.405, -0.242, 0.978, 0.096),
            (0.711, 0.386, -0.167, 0.815, 0.089),
            (0.762, 0.339, -0.122, 0.711, 0.1),
        ],
    );
    k.body(
        RUBBER,
        &[
            (0.741, 0.368, -0.113, 0.749, 0.085),
            (0.794, 0.36, -0.056, 0.713, 0.095),
            (0.817, 0.294, -0.007, 0.665, 0.084),
        ],
    );
    for i in 0..7 {
        k.panel(
            HIDE,
            vec3(0., 0.817, 0.148 + i as f32 * 0.073),
            vec3(0.28, 0.006, 0.017),
            0.008,
        );
    }
    // Tail deck, rubber flap, tubular grab bumper and reverse lens.
    k.panel(
        RUBBER,
        vec3(0., 0.555, 1.096),
        vec3(0.393, 0.022, 0.422),
        0.038,
    );
    for i in -3..=3 {
        k.block(
            GRAPHITE,
            vec3(i as f32 * 0.048, 0.571, 1.111),
            vec3(0.013, 0.01, 0.324),
        );
    }
    k.face(INK, vec3(0., 0.478, 1.433), vec3(0.315, 0.095, 0.05), 0.027);
    k.face(
        TAIL,
        vec3(0., 0.493, 1.462),
        vec3(0.263, 0.028, 0.009),
        0.012,
    );
    k.beam(
        RUBBER,
        vec3(0., 0.416, 1.407),
        vec3(0., 0.075, 1.488),
        0.392,
        0.017,
    );
    k.tube(
        GRAPHITE,
        vec3(-0.237, 0.42, 1.48),
        vec3(0.237, 0.42, 1.48),
        0.021,
    );
    // Endless belt with exposed bogies and two load-bearing slide rails.
    k.body(
        BELT,
        &[
            (0.032, 0.351, 0.105, 1.245, 0.01),
            (0.063, 0.366, 0.056, 1.303, 0.014),
            (0.214, 0.369, -0.052, 1.357, 0.02),
            (0.36, 0.361, -0.131, 1.285, 0.021),
        ],
    );
    for s in SIDES {
        let v = |x, y, z| vec3(s * x, y, z);
        for (j, z) in [0.183, 0.474, 0.737, 0.989, 1.20].into_iter().enumerate() {
            let r = if j == 4 { 0.129 } else { 0.091 };
            let hub = v(0.182, r + 0.04, z);
            k.lathe(
                RUBBER,
                hub,
                Vec3::X * s,
                &[(-0.012, r), (0.014, r), (0.019, r * 0.93), (0.02, r * 0.68)],
                16,
                true,
            );
            k.lathe(
                GRAPHITE,
                hub,
                Vec3::X * s,
                &[(0.019, r * 0.736), (0.023, r * 0.717), (0.026, r * 0.48)],
                16,
                true,
            );
            k.tube(STEEL, hub, hub + Vec3::X * s * 0.031, 0.02);
        }
        k.beam(
            STEEL,
            v(0.214, 0.113, 0.118),
            v(0.214, 0.14, 1.188),
            0.018,
            0.035,
        );
        k.beam(
            GRAPHITE,
            v(0.197, 0.139, 0.734),
            v(0.197, 0.425, 1.035),
            0.036,
            0.064,
        );
        k.tube(
            GRAPHITE,
            v(0.235, 0.419, 1.328),
            v(0.235, 0.419, 1.485),
            0.019,
        );
        k.panel(
            INK,
            v(0.236, 0.289, 0.329),
            vec3(0.174, 0.026, 0.811),
            0.032,
        );
        for i in 0..12 {
            k.block(
                STEEL,
                v(0.245, 0.304, i as f32 * 0.057),
                vec3(0.15, 0.006, 0.017),
            );
        }
        suspension(&mut k, s);
        // Twin LED eyebrows sit above the intake.
        k.beam(
            INK,
            v(0., 0.644, -1.158),
            v(0.243, 0.713, -1.074),
            0.083,
            0.099,
        );
        k.beam(
            HEAD,
            v(0.02, 0.668, -1.196),
            v(0.219, 0.72, -1.118),
            0.043,
            0.026,
        );
        k.beam(
            HEAD,
            v(0.219, 0.72, -1.118),
            v(0.255, 0.715, -1.036),
            0.014,
            0.014,
        );
        k.tube(INK, v(0., 0.44, -1.228), v(0.251, 0.44, -1.131), 0.023);
        k.tube(INK, v(0.251, 0.44, -1.131), v(0.275, 0.365, -0.835), 0.023);
        k.tube(
            STEEL,
            v(0.213, 0.956, -0.591),
            v(0.174, 1.25, -0.433),
            0.011,
        );
    }
    k.body(
        GLASS,
        &[
            (0.909, 0.416, -0.822, -0.54, 0.11),
            (1.087, 0.464, -0.717, -0.503, 0.116),
            (1.262, 0.334, -0.554, -0.419, 0.066),
        ],
    );
    k.body(
        INK,
        &[
            (1.253, 0.355, -0.568, -0.418, 0.059),
            (1.273, 0.337, -0.55, -0.409, 0.064),
        ],
    );
    k.face(INK, vec3(0., 0.54, -1.19), vec3(0.349, 0.123, 0.044), 0.029);
    for i in -5..=5 {
        k.block(
            GRAPHITE,
            vec3(i as f32 * 0.027, 0.545, -1.215),
            vec3(0.009, 0.078, 0.008),
        );
    }
    k.tube(
        GRAPHITE,
        vec3(0., 0.697, -0.27),
        vec3(0., 1.06, -0.397),
        0.036,
    );
    k.face(
        INK,
        vec3(0., 1.031, -0.407),
        vec3(0.23, 0.116, 0.067),
        0.021,
    );
    k.face(
        (4, 0x4abace),
        vec3(0., 1.032, -0.372),
        vec3(0.19, 0.078, 0.009),
        0.015,
    );
    k
}

fn suspension(k: &mut Kit, s: f32) {
    let v = |x, y, z| vec3(s * x, y, z);
    let knuckle = v(0.507, 0.154, -0.805);
    for dy in [0., 0.11] {
        for z in [-0.96, -0.517] {
            k.tube(
                GRAPHITE,
                knuckle + Vec3::Y * dy,
                v(0.166, 0.264 + dy, z),
                0.023,
            );
        }
    }
    k.tube(
        STEEL,
        knuckle - Vec3::Y * 0.093,
        knuckle + Vec3::Y * 0.148,
        0.031,
    );
    let top = v(0.329, 0.586, -0.668);
    k.tube(STEEL, knuckle, top, 0.017);
    k.tube(BELT, knuckle.lerp(top, 0.31), top, 0.027);
    let q = Quat::from_rotation_arc(Vec3::Y, (top - knuckle).normalize());
    let coil = |i: usize| {
        let u = i as f32 / 64.;
        let (a, b) = (TAU * 6.5 * u).sin_cos();
        knuckle.lerp(top, 0.19 + 0.68 * u) + q * vec3(a, 0., b) * 0.043
    };
    for j in 0..64 {
        k.tube(ORANGE, coil(j), coil(j + 1), 0.007);
    }
}

fn ski() -> Kit {
    let mut k = Kit::default();
    let blade = [
        (-0.704, 0.235, 0.068),
        (-0.663, 0.143, 0.13),
        (-0.541, 0.064, 0.163),
        (-0.363, 0.027, 0.168),
        (0.184, 0.027, 0.16),
        (0.373, 0.067, 0.126),
    ];
    for seg in blade.windows(2) {
        let [(a, h, w), (b, l, d)] = [seg[0], seg[1]];
        k.beam(BELT, vec3(0., h, a), vec3(0., l, b), (w + d) * 0.5, 0.048);
        k.tube(
            GRAPHITE,
            vec3(0., h + 0.021, a),
            vec3(0., l + 0.021, b),
            0.011,
        );
    }
    k.tube(
        ORANGE,
        vec3(0., 0.216, -0.695),
        vec3(0., 0.235, -0.582),
        0.021,
    );
    k.tube(
        ORANGE,
        vec3(0., 0.235, -0.582),
        vec3(0., 0.045, -0.24),
        0.021,
    );
    k.panel(INK, vec3(0., 0.065, 0.), vec3(0.097, 0.064, 0.259), 0.022);
    k
}

fn controls() -> Kit {
    let mut k = Kit::default();
    for s in SIDES {
        let a = vec3(0., 1.053, 0.);
        let b = vec3(s * 0.221, 1.095, 0.134);
        k.tube(STEEL, a, b, 0.019);
        k.tube(RUBBER, b, vec3(s * 0.411, 1.095, 0.179), 0.021);
        k.tube(
            GRAPHITE,
            vec3(s * 0.246, 1.091, 0.119),
            vec3(s * 0.39, 1.085, 0.124),
            0.007,
        );
        k.cushion(
            INK,
            vec3(s * 0.344, 1.092, 0.082),
            vec3(0.207, 0.103, 0.036),
            0.016,
            Quat::from_rotation_y(-s * 0.26),
        );
        k.tube(
            AMBER,
            vec3(s * 0.303, 1.087, 0.052),
            vec3(s * 0.393, 1.087, 0.077),
            0.007,
        );
    }
    k
}

fn cleats() -> Kit {
    let mut k = Kit::default();
    for i in 0..15 {
        k.block(
            RUBBER,
            vec3(0., 0.028, 0.19 + i as f32 * TRACK_PITCH),
            vec3(0.406, 0.045, 0.028),
        );
    }
    k
}

fn roof_rack() -> Kit {
    let mut k = Kit::default();
    for z in [-0.415, 0.654] {
        for s in SIDES {
            k.panel(
                INK,
                vec3(s * 0.653, 1.576, z),
                vec3(0.117, 0.131, 0.197),
                0.035,
            );
        }
        k.panel(STEEL, vec3(0., 1.649, z), vec3(1.632, 0.042, 0.097), 0.03);
        for y in [1.69, 1.746] {
            k.panel(INK, vec3(0., y, z), vec3(1.157, 0.035, 0.096), 0.021);
        }
    }
    k
}

fn skis(c: Finish) -> Kit {
    let mut k = Kit::default();
    for x in [-0.119, 0.119] {
        k.panel(c, vec3(x, 0., 0.), vec3(0.126, 0.023, 1.818), 0.032);
        k.beam(c, vec3(x, 0., -0.903), vec3(x, 0.071, -1.085), 0.134, 0.024);
        for z in [-0.259, 0.101] {
            k.panel(BELT, vec3(x, 0.051, z), vec3(0.105, 0.083, 0.165), 0.038);
        }
    }
    k
}

#[cfg(test)]
pub(super) fn panels(out: &mut Vec<[Vec3; 3]>) {
    for (model, offset) in [
        (body(ORANGE), Vec3::ZERO),
        (chassis(), Vec3::ZERO),
        (controls(), vec3(0., 0., -0.397)),
        (ski(), vec3(0.507, 0., -0.805)),
        (ski(), vec3(-0.507, 0., -0.805)),
        (cleats(), Vec3::ZERO),
    ] {
        out.extend(model.triangles().map(|face| face.map(|p| p + offset)));
    }
}

#[test]
fn contact_and_pick_envelope() {
    let (nose, tail, width) = super::bounds(Snowmobile);
    for (part, at) in [
        (body(ORANGE), Vec3::ZERO),
        (chassis(), Vec3::ZERO),
        (ski(), vec3(0.507, 0., -0.805)),
        (controls(), vec3(0., 0., -0.397)),
        (cleats(), Vec3::ZERO),
    ] {
        for v in part.vertices().map(|p| p + at) {
            assert!(
                v.is_finite()
                    && (nose..=tail).contains(&v.z)
                    && v.x.abs() <= width * 0.5
                    && v.y >= -0.001,
                "{v:?}"
            );
        }
    }
}
