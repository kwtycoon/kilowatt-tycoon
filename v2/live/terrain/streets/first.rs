//! Brick shops and two small public spaces facing the side streets. The
//! street clock and court are landmarks from opposite ends of the block.
use super::{lettering::sign, *};
use kilowatt_tycoon::resources::GameClock;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const ENAMEL: u32 = 0x23393c;
const BRASS: u32 = 0xca9250;
const IRON: u32 = 0x293238;
const CREAM: u32 = 0xf3e4c6;

// Keep the tower in its static brick batch. Only the eight hands need
// transforms, parented to the same row so they disappear with its cutaway.
#[derive(Default)]
pub(in super::super) struct Clock(pub(super) Option<Vec3>);

#[derive(Component)]
struct Hand {
    face: Quat,
    period: f32,
}

impl Hand {
    fn rotation(&self, seconds: f32) -> Quat {
        self.face * Quat::from_rotation_z(-TAU * (seconds / self.period).fract())
    }
}

pub(in super::super) fn install(app: &mut App) {
    app.add_systems(PostUpdate, sync_hands.before(TransformSystems::Propagate));
}

fn sync_hands(clock: Res<GameClock>, mut hands: Query<(&Hand, &mut Transform)>) {
    for (hand, mut transform) in &mut hands {
        let rotation = hand.rotation(clock.game_time);
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
    }
}

impl Clock {
    // Each town builds its own tower around the same four working faces.
    pub(in super::super) fn dials(b: &mut Block, p: Vec3, backlit: bool) -> Self {
        for k in 0..4 {
            let rot = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
            let center = p + rot * vec3(0., 2.08, 1.55);
            let v = |angle: f32| rot * vec3(angle.sin(), angle.cos(), 0.);
            let out = rot * Vec3::Z;
            for (r, a, length, tint) in [
                (1.221, 0., 0.125, IRON),
                (1.124, 0.124, 0.034, BRASS),
                (1.071, 0.157, 0.016, CREAM),
            ] {
                let dial = if backlit && tint == CREAM {
                    &mut b.windows
                } else {
                    &mut b.walls
                };
                dial.add(
                    Cylinder::new(r, length).mesh().resolution(36).build(),
                    center + out * (a + length * 0.5),
                    Vec3::ONE,
                    rot * Quat::from_rotation_x(FRAC_PI_2),
                    tint,
                );
            }
            for j in 0..12 {
                let t = j as f32 * PI / 6.;
                b.fixtures.add(
                    Cuboid::default().into(),
                    center + v(t) * 0.934 + out * 0.189,
                    vec3(0.068, if j % 3 == 0 { 0.196 } else { 0.133 }, 0.03),
                    rot * Quat::from_rotation_z(-t),
                    IRON,
                );
            }
            b.fixtures
                .rod(center + out * 0.205, center + out * 0.303, 0.09, BRASS);
        }
        Self(Some(p))
    }

    pub(in super::super) fn spawn(
        self,
        row: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) {
        let Some(origin) = self.0 else { return };
        let hand = meshes.add(Mesh::from(Cuboid::default()).translated_by(Vec3::Y * 0.36));
        let bronze = materials.add(StandardMaterial {
            base_color: Color::srgb_u8(0x22, 0x29, 0x28),
            perceptual_roughness: 0.41,
            metallic: 0.42,
            ..default()
        });
        for k in 0..4 {
            let face = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
            for (period, offset, length, width) in
                [(43_200., 0.223, 0.71, 0.109), (3_600., 0.268, 0.92, 0.069)]
            {
                let center = origin + face * vec3(0., 2.08, 1.55 + offset);
                row.spawn((
                    Hand { face, period },
                    Transform::from_translation(center)
                        .with_rotation(face)
                        .with_scale(vec3(width, length, 0.034)),
                    Mesh3d(hand.clone()),
                    MeshMaterial3d(bronze.clone()),
                    bevy::light::NotShadowCaster,
                    Pickable::IGNORE,
                ));
            }
        }
    }
}

pub(super) fn cistern(b: &mut Block, p: Vec3) {
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let a = p + vec3(0.89 * s, 0., 0.89 * t);
            b.fixtures.block(
                (a + Vec3::Y * 0.612).to_array(),
                [0.148, 1.246, 0.148],
                IRON,
            );
            beam_between(
                &mut b.fixtures,
                a,
                a + vec3(-1.78 * s, 1.187, 0.),
                0.072,
                IRON,
            );
        }
    }
    b.walls
        .post(p.x, p.z, p.y + 1.146, p.y + 3.672, 1.527, 0x77503a);
    for y in [1.23, 2.38, 3.57] {
        b.fixtures
            .post(p.x, p.z, p.y + y, p.y + y + 0.091, 1.556, IRON);
    }
    b.fixtures.add(
        Cone::new(1.768, 0.775).mesh().resolution(12).build(),
        p + Vec3::Y * 4.045,
        Vec3::ONE,
        Quat::IDENTITY,
        0x4b5e5b,
    );
}

pub(super) fn clock(b: &mut Block, x: f32, z: f32, h: f32) -> Vec3 {
    let p = vec3(x, h + 3.274, z - 1.62);
    // The extra storey raises the dials just above the street trees.
    b.brick.block(
        (p - Vec3::Y * 1.582).to_array(),
        [3.277, 3.394, 3.277],
        0xe9b395,
    );
    for i in 0..4 {
        let turn = Quat::from_rotation_y(FRAC_PI_2 * i as f32);
        for s in [-1., 1.] {
            let frame = p + turn * vec3(s * 0.467, -1.475, 1.661);
            b.walls.add(
                Cuboid::default().into(),
                frame,
                vec3(0.734, 1.981, 0.122),
                turn,
                IRON,
            );
            for j in -4..=4 {
                b.fixtures.add(
                    Cuboid::default().into(),
                    frame + turn * vec3(0., j as f32 * 0.206, 0.091),
                    vec3(0.686, 0.113, 0.099),
                    turn,
                    0x556165,
                );
            }
        }
    }
    b.brick.block(
        (p + Vec3::Y * 1.98).to_array(),
        [3.13, 3.96, 3.13],
        0xd59574,
    );
    for (y, w, t, c) in [
        (0.28, 3.49, 0.29, STONE),
        (0.54, 3.38, 0.19, COPING),
        (3.62, 3.26, 0.18, STONE),
        (3.93, 3.61, 0.25, COPING),
        (4.11, 3.79, 0.132, ENAMEL),
    ] {
        b.walls.block((p + Vec3::Y * y).to_array(), [w, t, w], c);
    }
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            b.stone.block(
                (p + vec3(s * 1.478, 2.07, t * 1.478)).to_array(),
                [0.291, 2.94, 0.291],
                STONE,
            );
        }
    }
    Clock::dials(b, p, false);
    b.fixtures.add(
        Cone::new(2.63, 1.832).mesh().resolution(4).build(),
        p + Vec3::Y * 5.082,
        Vec3::ONE,
        Quat::from_rotation_y(PI * 0.25),
        0x3b655c,
    );
    b.fixtures
        .post(p.x, p.z, p.y + 5.93, p.y + 6.81, 0.061, BRASS);
    b.fixtures.add(
        Sphere::new(0.153).mesh().ico(1).unwrap(),
        p + Vec3::Y * 6.834,
        Vec3::ONE,
        Quat::IDENTITY,
        BRASS,
    );
    p
}

fn escape(b: &mut Block, center: Vec3, w: f32, h: f32) {
    let x = center.x - w * 0.158;
    let z = center.z + 0.329;
    let length = 4.73;
    let mut y = 3.94;
    let mut side = -1.;
    while y + 1.2 < h {
        b.fixtures
            .block([x, y, z + 0.654], [length, 0.153, 1.35], IRON);
        for s in [-1., 1.] {
            let u = x + s * (length * 0.5 - 0.055);
            let p = vec3(u, y, z + 1.301);
            beam_between(&mut b.fixtures, p, p - vec3(0., 0.69, 1.31), 0.079, IRON);
            b.fixtures
                .block([u, y + 1., z + 0.65], [0.076, 0.068, 1.39], IRON);
            for j in 0..=5 {
                b.fixtures.block(
                    [u, y + 0.5, z + 0.261 * j as f32],
                    [0.047, 0.988, 0.047],
                    IRON,
                );
            }
        }
        b.fixtures
            .block([x, y + 1., z + 1.327], [length, 0.073, 0.071], IRON);
        for j in -8..=8 {
            b.fixtures.block(
                [x + j as f32 * 0.258, y + 0.55, z + 1.328],
                [0.034, 0.925, 0.034],
                IRON,
            );
        }
        if y > 4. {
            let base = vec3(x - side * 1.735, y - 3.22, z + 0.233);
            let diagonal = vec3(side * 3.47, 3.22, 0.);
            for depth in [0., 0.732] {
                let p = base + Vec3::Z * depth;
                beam_between(&mut b.fixtures, p, p + diagonal, 0.108, IRON);
                beam_between(
                    &mut b.fixtures,
                    p + Vec3::Y * 0.95,
                    p + diagonal + Vec3::Y * 0.95,
                    0.055,
                    IRON,
                );
            }
            for k in 1..=14 {
                b.fixtures.block(
                    (base + diagonal * (k as f32 / 15.) + Vec3::Z * 0.37).to_array(),
                    [0.245, 0.065, 0.776],
                    IRON,
                );
            }
        }
        side *= -1.;
        y += 3.22;
    }
}

pub(super) fn shop(
    b: &mut Block,
    x: f32,
    z: f32,
    w: f32,
    style: usize,
    trim: u32,
    h: f32,
) -> Option<Vec3> {
    let label = [
        "PAPER & INK",
        "FIRST ST COFFEE",
        "JUNIPER",
        "UNION MARKET",
        "CYCLE WORKS",
        "SOUL RECORDS",
        "PARK HOTEL",
        "CORA BAKES",
        "HILL PHARMACY",
        "NORTH END",
        "BUTTON & BOW",
        "LUNA PIZZA",
        "THE GREEN ROOM",
        "FREEMAN'S",
    ];
    let depth = if style.is_multiple_of(3) { 1.46 } else { 1.02 };
    let fascia = vec3(x, 3.48, z + depth * 0.934);
    let shade = if style.is_multiple_of(2) {
        trim
    } else {
        0x382f28
    };
    let width = (w - 0.79).min(label[style % label.len()].len() as f32 * 0.576 + 1.54);
    b.walls
        .block(fascia.to_array(), [width, 0.677, 0.139], shade);
    for s in [-1., 1.] {
        b.fixtures.block(
            (fascia + vec3(0., s * 0.29, 0.081)).to_array(),
            [width, 0.026, 0.041],
            BRASS,
        );
        b.fixtures.block(
            (fascia + vec3(s * (width * 0.5 - 0.084), 0., 0.081)).to_array(),
            [0.035, 0.6, 0.039],
            BRASS,
        );
    }
    sign(
        b,
        label[style % label.len()],
        fascia + Vec3::Z * 0.095,
        width - 0.68,
        0.427,
        CREAM,
    );
    if style % 3 == 2 {
        let rot = Quat::from_rotation_x(0.29);
        let n = (w / 0.721).floor() as i32;
        for i in 0..n {
            let u = x + ((i as f32 + 0.5) / n as f32 - 0.5) * (w - 0.52);
            b.walls.add(
                Cuboid::default().into(),
                vec3(u, 3.439, z + depth * 0.46),
                vec3(0.271, 0.031, depth),
                rot,
                CREAM,
            );
        }
    }
    // A rhythm of projecting stone brackets catches the afternoon sun.
    let count = (w / 0.649) as i32;
    for i in 0..count {
        let u = x + ((i as f32 + 0.5) / count as f32 - 0.5) * (w - 0.58);
        b.stone
            .block([u, h - 0.297, z + 0.2], [0.239, 0.227, 0.203], 0xbba796);
    }
    if h > 9. && !style.is_multiple_of(3) {
        escape(b, vec3(x, 0., z), w, h);
    }
    // A recessed walk-up menu and flowers beside the door, within the
    // furniture strip and clear of the two permanent pedestrian lanes.
    let s = if style.is_multiple_of(2) { -1. } else { 1. };
    let u = x + s * (w * 0.5 - 0.579);
    if style % 3 == 1 {
        let p = vec3(u, 0.81, z + 1.15);
        b.walls.add(
            Cuboid::default().into(),
            p,
            vec3(0.704, 1.231, 0.076),
            Quat::from_rotation_x(-0.169),
            WOOD,
        );
        b.paint.add(
            Cuboid::default().into(),
            p + Vec3::Z * 0.048,
            vec3(0.6, 1.113, 0.028),
            Quat::from_rotation_x(-0.169),
            ENAMEL,
        );
        for i in 0..6 {
            let t = i as f32;
            b.paint.block(
                (p + vec3(0., 0.341 - t * 0.119, 0.013 + t * 0.02)).to_array(),
                [if i % 2 == 0 { 0.42 } else { 0.311 }, 0.027, 0.034],
                CREAM,
            );
        }
        for v in [-0.294, 0.294] {
            beam_between(
                &mut b.walls,
                p + vec3(v, 0.612, -0.108),
                p + vec3(v, -0.68, -0.659),
                0.063,
                WOOD,
            );
        }
    } else {
        b.walls.post(u, z + 0.749, 0.132, 0.616, 0.276, 0x8d4831);
        b.fixtures.post(u, z + 0.749, 0.567, 0.704, 0.315, 0xb76c46);
        b.walls.post(u, z + 0.749, 0.696, 0.715, 0.268, 0x292822);
        let bud = Sphere::new(1.).mesh().ico(0).unwrap();
        for i in 0..9 {
            let n = i as f32;
            let p = vec3(
                u + n.sin() * 0.192,
                0.784 + n.cos() * 0.086,
                z + 0.749 + (n * 1.73).sin() * 0.188,
            );
            b.walls.add(
                bud.clone(),
                p,
                vec3(0.111, 0.167, 0.096),
                Quat::from_rotation_z(n * 0.76),
                0x344533,
            );
            b.walls.add(
                bud.clone(),
                p + Vec3::Y * 0.129,
                Vec3::splat(0.079),
                Quat::IDENTITY,
                [0xfbc452, 0xaa372e, 0xf1a65e][i % 3],
            );
        }
    }
    (style == 3).then(|| clock(b, x, z, h))
}

fn hoop(b: &mut Block, x: f32, z: f32, s: f32) {
    let rim = vec3(x, 3.174, z - s * 1.58);
    b.fixtures.post(x, z + s * 1.03, 0.118, 2.93, 0.119, ENAMEL);
    b.walls.post(x, z + s * 1.03, 0.13, 1.871, 0.174, 0x5c4035);
    let board = vec3(x, 3.529, z - s * 1.2);
    for t in [-1., 1.] {
        let start = vec3(x, 2.361, z + s * 1.03);
        beam_between(
            &mut b.fixtures,
            start,
            board + vec3(t * 0.69, 0.04, s * 0.075),
            0.108,
            ENAMEL,
        );
    }
    b.fixtures.block([x, 2.981, z], [0.18, 0.18, 2.213], ENAMEL);
    b.walls.block(board.to_array(), [1.81, 1.071, 0.069], CREAM);
    for (dx, dy, w, h) in [
        (0., 0.091, 0.629, 0.055),
        (0., -0.356, 0.629, 0.055),
        (-0.286, -0.132, 0.055, 0.461),
        (0.286, -0.132, 0.055, 0.461),
    ] {
        b.paint.block(
            (board + vec3(dx, dy, -s * 0.04)).to_array(),
            [w, h, 0.015],
            0x943824,
        );
    }
    b.fixtures.block(
        (rim + Vec3::Z * s * 0.319).to_array(),
        [0.227, 0.095, 0.146],
        0xc85a26,
    );
    b.fixtures.add(
        Torus::new(0.21, 0.24)
            .mesh()
            .major_resolution(20)
            .minor_resolution(6)
            .build(),
        rim,
        Vec3::ONE,
        Quat::IDENTITY,
        0xde5221,
    );
    for i in 0..10 {
        let a = i as f32 * TAU / 10.;
        beam_between(
            &mut b.walls,
            rim + vec3(a.cos(), 0., a.sin()) * 0.222,
            rim + vec3((a + 0.592).cos() * 0.147, -0.389, (a + 0.592).sin() * 0.147),
            0.014,
            CREAM,
        );
    }
}

fn court(b: &mut Block, x: f32, z: f32) {
    let ink = 0xd8d4ba;
    let arc = |b: &mut Block, v: f32, r: f32, a: f32, sweep: f32| {
        let n = (sweep.abs() * r * 2.3).ceil() as usize;
        let point = |k: usize| {
            let angle = a + sweep * k as f32 / n as f32;
            vec3(x + angle.cos() * r, 0.142, v + angle.sin() * r)
        };
        for k in 0..n {
            let (a, c) = (point(k), point(k + 1));
            let axis = c - a;
            b.paint.add(
                Rectangle::new(0.088, axis.length() + 0.011).into(),
                a.midpoint(c),
                Vec3::ONE,
                Quat::from_rotation_y(axis.x.atan2(axis.z)) * Quat::from_rotation_x(-FRAC_PI_2),
                ink,
            );
        }
    };
    b.stone.block([x, 0.059, z], [19.67, 0.12, 33.8], 0x555e55);
    b.walls.block([x, 0.116, z], [15., 0.012, 28.], 0x586d66);
    arc(b, z, 1.802, 0., TAU);
    b.paint.block([x, 0.129, z], [15., 0.015, 0.079], ink);
    for s in [-1., 1.] {
        let end = z + 14. * s;
        b.walls
            .block([x, 0.123, z + s * 11.09], [4.892, 0.008, 5.79], 0x965e49);
        b.paint.block([x, 0.13, end], [15.08, 0.015, 0.078], ink);
        b.paint
            .block([x + 7.5 * s, 0.131, z], [0.08, 0.012, 28.], ink);
        b.paint
            .block([x, 0.13, z + s * 8.181], [4.94, 0.015, 0.08], ink);
        arc(b, z + s * 8.181, 1.8, 0., TAU);
        arc(b, z + s * 12.42, 6.75, 0., -s * PI);
        hoop(b, x, end, s);
        for t in [-1., 1.] {
            b.paint.block(
                [x + t * 6.75, 0.131, end - s * 0.787],
                [0.079, 0.015, 1.58],
                ink,
            );
            b.paint.block(
                [x + t * 2.45, 0.131, end - s * 2.91],
                [0.079, 0.015, 5.82],
                ink,
            );
            // Offset the gates from the pedestrian path and the basket.
            let gate = x + t * 9.51;
            for k in 0..=6 {
                b.fixtures.block(
                    [gate, 1.4, z + s * (1.279 + 2.53 * k as f32)],
                    [0.078, 2.58, 0.078],
                    ENAMEL,
                );
            }
            for h in [0.32, 1.27, 2.68] {
                b.fixtures
                    .block([gate, h, z + s * 8.86], [0.043, 0.055, 15.22], ENAMEL);
            }
        }
        let dz = z + s * 16.458;
        for k in -4..=4 {
            b.fixtures.block(
                [x + k as f32 * 2.377, 1.4, dz],
                [0.081, 2.58, 0.081],
                ENAMEL,
            );
        }
        for h in [0.33, 0.88, 1.44, 2., 2.68] {
            b.fixtures.block([x, h, dz], [19., 0.056, 0.046], ENAMEL);
        }
        for k in -4..4 {
            beam_between(
                &mut b.fixtures,
                vec3(x + k as f32 * 2.377, 0.341, dz),
                vec3(x + (k + 1) as f32 * 2.377, 2.675, dz),
                0.036,
                ENAMEL,
            );
        }
    }
    b.stone
        .block([x + 11.875, 0.086, z], [4.266, 0.076, 2.184], CONCRETE);
    for side in [-1., 1.] {
        let p = vec3(x + 10.99, 0., z + 6.236 * side);
        b.stone
            .block([p.x, 0.081, p.z], [2.21, 0.08, 7.69], CONCRETE);
        for u in [-1., 1.] {
            for k in 0..2 {
                let x = p.x + 0.64 * k as f32;
                let y = 0.689 + 0.42 * k as f32;
                b.walls
                    .block([x, y, p.z + u * 1.77], [0.48, 0.082, 3.41], WOOD);
                for t in [-1., 1.] {
                    b.fixtures.block(
                        [x, y * 0.5, p.z + u * 1.77 + t * 1.2],
                        [0.102, y, 0.103],
                        IRON,
                    );
                }
            }
        }
    }
}

fn picnic(b: &mut Block, x: f32, z: f32) {
    for s in [-1., 1.] {
        for i in [-1., 1.] {
            beam_between(
                &mut b.fixtures,
                vec3(x + s * 0.383, 0.914, z + 0.671 * i),
                vec3(x - s * 0.402, 0.154, z + 0.671 * i),
                0.073,
                IRON,
            );
        }
        b.walls
            .block([x + s * 0.811, 0.597, z], [0.321, 0.084, 1.913], WOOD);
        b.fixtures
            .block([x, 0.53, z + s * 0.671], [1.765, 0.064, 0.073], IRON);
    }
    for i in -2..=2 {
        b.walls.block(
            [x + i as f32 * 0.185, 0.934, z],
            [0.171, 0.081, 1.98],
            0xac7343,
        );
    }
}

// String lights over a long community table and a striped café terrace.
fn square(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.079, z], [20.27, 0.136, 24.3], 0xb4a084);
    for side in [-1., 1.] {
        b.stone
            .block([x + side * 11.94, 0.084, z], [3.72, 0.096, 4.31], CONCRETE);
        b.brick.block(
            [x, 0.135, z + side * 11.72],
            [20.27, 0.037, 0.481],
            0xb8856e,
        );
        for i in [-1., 1.] {
            let u = x + i * 6.92;
            let v = z + side * 11.42;
            b.brick
                .block([u, 0.449, v], [5.963, 0.593, 0.769], 0xdebb9a);
            b.stone.block([u, 0.793, v], [6.134, 0.122, 0.873], STONE);
        }
        for t in [-1., 1.] {
            let v = z + t * 7.31;
            let u = x - 4.64 + side * 2.341;
            picnic(b, u, v);
            let cloth = if t == side { 0xa6573e } else { 0xd6a760 };
            b.fixtures.post(u, v, 0.146, 3.124, 0.055, STEEL);
            b.walls.add(
                Cone::new(1.745, 0.53).mesh().resolution(10).build(),
                vec3(u, 2.753, v),
                Vec3::ONE,
                Quat::IDENTITY,
                cloth,
            );
            b.fixtures.post(u, v, 2.961, 3.161, 0.075, BRASS);
        }
    }
    let east = x + 4.793;
    for i in -2..=2 {
        let v = z + i as f32 * 4.374;
        b.fixtures
            .block([east, 3.351, v], [7.11, 0.154, 0.249], ENAMEL);
        for s in [-1., 1.] {
            let u = east + 2.914 * s;
            b.walls.block([u, 1.736, v], [0.237, 3.309, 0.237], WOOD);
            b.fixtures.block([u, 0.363, v], [0.31, 0.456, 0.31], IRON);
            beam_between(
                &mut b.walls,
                vec3(u, 2.458, v),
                vec3(u - 0.958 * s, 3.298, v),
                0.139,
                WOOD,
            );
        }
        if i == 2 {
            continue;
        }
        for k in 0..=1 {
            let u = east - 1.278 + k as f32 * 2.59;
            picnic(b, u, v + 2.187);
        }
        // Draped festoons under the open slats.
        let point = |j: i32| {
            vec3(
                east,
                2.841 + (j as f32 * 0.25 - 1.).powi(2) * 0.481,
                v + j as f32 * 0.54675,
            )
        };
        for j in 0..8 {
            beam_between(&mut b.fixtures, point(j), point(j + 1), 0.023, IRON);
            let bulb = point(j) - Vec3::Y * 0.1;
            b.fixtures
                .post(bulb.x, bulb.z, bulb.y, bulb.y + 0.131, 0.047, IRON);
            b.windows.add(
                Sphere::new(0.085).mesh().ico(0).unwrap(),
                bulb - Vec3::Y * 0.044,
                Vec3::ONE,
                Quat::IDENTITY,
                IVORY,
            );
        }
    }
    for j in -8..=8 {
        b.walls.block(
            [east + j as f32 * 0.419, 3.506, z],
            [0.153, 0.219, 18.951],
            0x92603b,
        );
    }
    for i in -12..=12 {
        b.walls.block(
            [east, 3.668, z + i as f32 * 0.754],
            [7.136, 0.101, 0.145],
            0xb58152,
        );
    }
    for k in -3..=3 {
        for i in [-1., 1.] {
            b.paint.block(
                [
                    x - 4.61 + 0.701 * k as f32,
                    0.158,
                    z + i * (3.8 - (k as f32).abs() * 0.536),
                ],
                [0.631, 0.014, 0.418],
                0x886a56,
            );
        }
    }
}

pub(super) fn park(b: &mut Block, w: f32, d: f32, road: f32) {
    if d - road < 38. {
        return;
    }
    let center = (d + road + 8.) * 0.5;
    court(b, -w - 33.5, center);
    square(b, w + 33.3, center);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_dials_show_local_time_clockwise() {
        for k in 0..4 {
            let face = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
            let hour = Hand {
                face,
                period: 43_200.,
            };
            let minute = Hand {
                face,
                period: 3_600.,
            };
            let three_pm = 15. * 3600.;
            let right = face * Vec3::X;
            assert!((hour.rotation(three_pm) * Vec3::Y).distance(right) < 1e-5);
            assert!((minute.rotation(three_pm + 900.) * Vec3::Y).distance(right) < 1e-5);
            assert!((minute.rotation(three_pm + 1800.) * Vec3::Y).distance(Vec3::NEG_Y) < 1e-5);
            assert!((hour.rotation(86_400.) * Vec3::Y).distance(Vec3::Y) < 1e-5);
        }
    }

    #[test]
    fn civic_spaces_stay_low_and_outside_both_arteries() {
        let mut block = Block::default();
        park(&mut block, 32., 26., -22.);
        let mut total = 0;
        for mesh in [
            block.walls,
            block.fixtures,
            block.paint,
            block.stone,
            block.brick,
            block.windows,
        ]
        .into_iter()
        .filter_map(|b| b.0)
        {
            total += mesh.count_vertices();
            for &p in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                let [x, y, z] = p;
                let setback = x.abs() - 32.;
                assert!(
                    (19.45..50.).contains(&setback)
                        && (-17.5..29.5).contains(&z)
                        && y < setback * 0.18,
                    "outside civic parcel {p:?}"
                );
            }
        }
        assert!(total > 0 && total < 38_000);
    }
}
