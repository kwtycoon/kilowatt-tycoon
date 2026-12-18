//! Distribution side of the charging cabinets. The incoming section and each
//! branch share the same backing. The output shelf is specific to the
//! converter family. Dimensions below are in mm on the compact chassis.
use super::*;
use Plane::{Front, Rear, Top};
use detail::{stamp, strip};

#[path = "testing.rs"]
mod testing;

const BLACK: u32 = 0x192733;
const GRAPHITE: u32 = 0x344350;
const STEEL: u32 = 0xb4bfc0;
const STONE: u32 = 0xe1e1d5;
const CU: u32 = 0xce8057;
const AMBER: u32 = 0xffb343;
const ORANGE: u32 = 0xdf682b;
const BLUE: u32 = 0x418eab;
const GREEN: u32 = 0x31806b;

fn mm(x: f32, y: f32, z: f32) -> Vec3 {
    vec3(x, y, z) * 0.001
}
fn mark(batch: &mut Batch, p: Vec3, w: f32, h: f32, id: usize) {
    batch.decal(
        Front,
        p,
        w * 0.001,
        h * 0.001,
        [256 * (id % 4), 64 * (id / 4), 256, 64],
    );
}

fn transform(b: &mut Batch, t: Transform) {
    for p in &mut b.positions {
        *p = t.transform_point(Vec3::from(*p)).to_array();
    }
    for n in &mut b.normals {
        *n = (t.rotation * Vec3::from(*n)).to_array();
    }
}

pub(super) fn build(l: Layout, number: usize, groups: &mut Vec<Group>) {
    let mut door = Group::new(Joint::Rear, Some(Part::Rear));
    door.parts.rear_hatch(l.model);
    instruments::rear_label(&mut door.parts.labels, l.model, number);
    backing(l, &mut door);
    let mut bay = Group::new(Joint::Frame, Some(Part::Inlet));
    if l.ac {
        testing::pedestal(l, &mut bay.parts);
    } else {
        carrier(l, &mut bay);
        intake(l, &mut bay);
        branches(l, &mut bay);
        output(l, &mut bay);
    }
    testing::barrier(l, &mut bay.parts);
    let p = &mut bay.parts;
    for b in [
        &mut p.steel,
        &mut p.rubber,
        &mut p.enamel,
        &mut p.glass,
        &mut p.led,
        &mut bay.ink,
    ] {
        transform(b, l.distribution());
    }
    groups.extend([bay, door]);
    if !l.ac {
        groups.push(guard(l));
    }
    for i in 0..l.modules() {
        groups.push(lever(i));
    }
}

/// The same numbered hatch appears outside in the lot. Its pressed
/// liner, latch links and the series-specific circuit card travel with it.
fn backing(l: Layout, g: &mut Group) {
    let p = &mut g.parts;
    let w = l.width;
    let h = l.top - l.bottom;
    let y = (l.bottom + l.top) * 0.5;
    let z = -l.front + 0.001;
    let k = l.k;
    p.steel.case(
        Front,
        vec3(0., y, z),
        vec3(w + 0.006, h - 0.056, 0.004),
        0.008,
        0x95a4a7,
    );
    for s in [-1_f32, 1.] {
        let edge = vec3(s * (w * 0.5 - 0.010), y, z + 0.004);
        p.rubber
            .case(Front, edge, vec3(0.013, h - 0.071, 0.006), 0.003, BLACK);
        p.rubber.case(
            Front,
            vec3(0., y + s * (h * 0.5 - 0.039), z + 0.004),
            vec3(w - 0.018, 0.013, 0.006),
            0.003,
            BLACK,
        );
        let rail = vec3(s * (w * 0.5 - 0.034), y, z + 0.005);
        p.steel
            .case(Front, rail, vec3(0.017, h - 0.152, 0.009), 0.003, 0x68787e);
        for j in 0..5 {
            let a = rail + vec3(0., (j as f32 - 2.) * (h - 0.210) * 0.25, 0.005);
            p.steel.screw(Front, a, 0.005);
        }
    }
    if l.ac {
        for a in [l.bottom + 0.101, l.top - 0.101] {
            let q = vec3(l.rear_hinge().x, a, z);
            p.steel
                .case(Front, q + Vec3::X * 0.018, mm(39., 64., 9.), 0.003, STEEL);
            p.steel
                .turned(q, Vec3::Y, &[(-0.034, 0.007), (0.034, 0.007)], STEEL);
        }
        return;
    }
    let card = vec3(0., y + 0.191 * k, z + 0.006);
    p.rubber
        .case(Front, card, mm(271., 330., 6.) * k, 0.004, GRAPHITE);
    g.ink.decal(
        Front,
        card + Vec3::Z * 0.0033 * k,
        0.255 * k,
        0.319 * k,
        [204 * (l.model - 2), 512, 204, 320],
    );
    p.rubber.case(
        Front,
        vec3(0., 0.585, z + 0.005),
        vec3(w - 0.141, 0.451, 0.004),
        0.005,
        GRAPHITE,
    );
    p.steel
        .louvres(Front, vec3(0., 0.383, z + 0.009), w - 0.156, 15);
    g.ink.decal(
        Front,
        vec3(0., l.top - 0.144, z + 0.004),
        0.227 * k,
        0.043 * k,
        [512, 832, 512, 96],
    );
    // Stepped hinge ears and the underside of the outside pull.
    for a in [l.bottom + 0.219, y, l.top - 0.308] {
        let q = vec3(l.rear_hinge().x + 0.010, a, z);
        p.steel.case(Front, q, mm(36., 108., 9.), 0.003, STEEL);
        p.steel.turned(
            q - Vec3::X * 0.010,
            Vec3::Y,
            &[(-0.047, 0.008), (0.047, 0.008)],
            0xadbabe,
        );
    }
    p.steel.case(
        Front,
        vec3((l.width - 0.092) * 0.29, 1., z + 0.007),
        mm(27., 135., 10.),
        0.004,
        STEEL,
    );
}

fn carrier(l: Layout, g: &mut Group) {
    let p = &mut g.parts;
    let width = l.span() * 1000.;
    let height = (l.top - l.bottom) * 1000. / l.k;
    let y = height * 0.5;
    let depth = if l.model == 2 { 54. } else { 92. };
    p.steel.case(
        Front,
        mm(0., y, -4.),
        mm(width + 20., height - 36., 7.),
        0.004,
        0x66767f,
    );
    p.rubber.case(
        Front,
        mm(0., y, -0.1),
        mm(width - 9., height - 69., 2.),
        0.004,
        0x243540,
    );
    for s in [-1., 1.] {
        let x = s * (width * 0.5 + 5.);
        strip(
            &mut p.steel,
            mm(x, y, depth * 0.5 - 2.),
            mm(9., height - 36., depth),
            0x8a9494,
        );
        let lip = mm(x, y, depth - 2.);
        strip(&mut p.rubber, lip, mm(14., height - 39., 7.), 0x252d30);
        for j in 0..8 {
            let at = mm(x, 55. + j as f32 * (height - 110.) / 7., depth + 2.);
            p.steel.screw(Front, at, 0.005);
        }
        for j in 0..50 {
            stamp(
                &mut p.rubber,
                Front,
                mm(
                    s * (width * 0.5 - 12.),
                    57. + j as f32 * (height - 114.) / 49.,
                    1.1,
                ),
                0.006,
                0.012,
                0x101921,
            );
        }
    }
    // Deep slotted wireways separate the incoming, branch and output decks.
    for h in [191., 544., 951., height - 118.] {
        duct(p, mm(0., h, 9.), width - 25.);
    }
    for h in [339., 472., 760., 1067.] {
        let a = mm(0., h, 3.);
        strip(&mut p.steel, a, mm(width - 40., 32., 5.), 0x818f95);
        for sign in [-1., 1.] {
            strip(
                &mut p.steel,
                a + mm(0., sign * 16., 4.),
                mm(width - 40., 3., 6.),
                STEEL,
            );
            p.steel
                .screw(Front, a + mm(sign * (width * 0.5 - 32.), 0., 3.), 0.005);
        }
    }
    g.ink.decal(
        Front,
        mm(0., height - 71., 3.),
        0.143,
        0.071,
        [204 * (l.model - 2), 384, 204, 128],
    );
    for sign in [-1., 1.] {
        let x = (width + 262.) * 0.25 * sign;
        g.ink.decal(
            Front,
            mm(x, height - 72., 3.),
            0.067,
            0.025,
            if sign < 0. {
                [768, 928, 256, 96]
            } else {
                [512, 928, 256, 96]
            },
        );
    }
}

fn duct(p: &mut Parts, a: Vec3, width: f32) {
    p.steel.case(Front, a, mm(width, 29., 18.), 0.003, 0x89989e);
    let count = (width * 0.08) as usize;
    for j in 1..count {
        let x = width * (j as f32 / count as f32 - 0.5);
        stamp(
            &mut p.rubber,
            Front,
            a + mm(x, 0., 9.4),
            0.005,
            0.022,
            GRAPHITE,
        );
    }
    for sign in [-1., 1.] {
        strip(
            &mut p.steel,
            a + mm(0., sign * 13., 10.),
            mm(width - 4., 2., 3.),
            STEEL,
        );
    }
}

fn wire(b: &mut Batch, path: &[Vec3], r: f32, colour: u32) {
    let mut pts = [(Vec3::ZERO, 0.); 10];
    for (item, &point) in pts.iter_mut().zip(path) {
        *item = (point, r * 0.001);
    }
    b.tube(&pts[..path.len()], colour);
}

fn collar(b: &mut Batch, p: Vec3, r: f32, h: f32, c: u32) {
    b.bore(
        p,
        Vec3::Y,
        &[(-h * 0.0005, r * 0.001), (h * 0.0005, r * 0.001)],
        c,
    );
}

/// Incoming deck. The common supply follows the site breaker. These
/// terminals and the fuse pack are indicators, not a second site switch.
fn intake(l: Layout, g: &mut Group) {
    let w = l.span() * 1000.;
    let p = &mut g.parts;
    let mid = l.test_center().x * 1000.;
    let x_aux = if l.model == 2 { 96. } else { 129. };
    let pitch = l.terminal_pitch() * 1000.;
    let heavy = if matches!(l.model, 4 | MCS) { 10. } else { 7. };
    let shell = if matches!(l.model, 4 | MCS) {
        0xaab9bd
    } else {
        STONE
    };
    let left = mid - pitch;
    // Sealed entry shelf. Every gland, including the small earth
    // returns, has a real socket instead of ending above the floor.
    p.steel.case(
        Top,
        mm(0., 33., 19.),
        mm(w - 23., 18., 54.),
        0.004,
        0x849397,
    );
    strip(
        &mut p.rubber,
        mm(0., 29., 46.),
        mm(w - 31., 4., 2.),
        GRAPHITE,
    );
    for i in 0..5 {
        p.steel.screw(
            Front,
            mm((i as f32 - 2.) * (w - 52.) * 0.25, 34., 47.),
            0.0034,
        );
    }
    for (i, colour) in [0x483a37, BLACK, 0x77838b, BLUE].into_iter().enumerate() {
        let x = left + pitch * i as f32;
        let gland = mm(x, 62., 22.);
        collar(&mut p.rubber, gland, 15., 40., BLACK);
        for dy in [-10., 6.] {
            collar(&mut p.steel, gland + mm(0., dy, 0.), 16., 6., STEEL);
        }
        wire(
            &mut p.rubber,
            &[
                mm(x, 39., 22.),
                mm(x, 89., 22.),
                mm(x, 110., 20.),
                mm(x, 158., 13.),
                mm(x, 181., 10.),
            ],
            heavy + 1.,
            colour,
        );
        collar(&mut p.rubber, mm(x, 96., 21.), heavy + 1.8, 8., STONE);
        if i == 3 {
            continue;
        }
        for (start, end) in [(205., 266.), (419., 465.), (483., 531.)] {
            wire(
                &mut p.rubber,
                &[
                    mm(x, start - 6., 12.),
                    mm(x, start + 8., 18.),
                    mm(x, end - 8., 20.),
                    mm(x, end + 8., 17.),
                ],
                heavy,
                colour,
            );
            collar(
                &mut p.rubber,
                mm(x, end - 9., 20.),
                heavy + 0.6,
                9.,
                if start > 450. { ORANGE } else { STONE },
            );
        }
        let at = mm(x, 341., 16.);
        p.rubber
            .case(Front, at, mm(pitch - 0.7, 158., 28.), 0.004, shell);
        for d in [-1., 1.] {
            let q = at + mm(0., d * 62., 16.);
            p.rubber
                .case(Front, q, mm(pitch - 10., 22., 7.), 0.003, GRAPHITE);
            p.steel.screw(Front, q + mm(0., 0., 4.), 0.008);
            for j in 0..4 {
                stamp(
                    &mut p.rubber,
                    Front,
                    at + mm((j as f32 - 1.5) * 6., d * 44., 14.4),
                    0.002,
                    0.008,
                    0x586976,
                );
            }
        }
        let cap = mm(x, 471., 15.);
        p.steel
            .case(Front, cap, mm(pitch - 3., 45., 24.), 0.003, GRAPHITE);
        p.steel.screw(Front, cap + mm(0., 8., 13.), 0.007);
        stamp(
            &mut p.rubber,
            Front,
            cap + mm(0., -10., 12.4),
            0.022,
            0.004,
            ORANGE,
        );
    }
    // Ganged contactor, inspection window and independent signal lens.
    let q = mm(mid, 341., 30.);
    p.rubber
        .case(Front, q, mm(2.85 * pitch, 72., 13.), 0.004, 0x425762);
    mark(&mut g.ink, q + mm(-15., 16., 6.9), 70., 20., 8);
    p.steel.case(
        Front,
        q + mm(-12., -13., 8.),
        mm(72., 19., 4.),
        0.003,
        BLACK,
    );
    for i in -3..=3 {
        strip(
            &mut p.steel,
            q + mm(i as f32 * 9. - 12., -13., 11.),
            mm(3., 15., 3.),
            0x5e707b,
        );
    }
    let lamp = q + mm(40., 12., 7.);
    p.rubber
        .turned(lamp, Vec3::Z, &[(0., 0.012), (0.003, 0.011)], BLACK);
    p.led
        .turned(lamp, Vec3::Z, &[(0.003, 0.008), (0.005, 0.007)], 0xffffff);
    mark(&mut g.ink, mm(mid, 544., 19.), 116., 24., 0);

    // Auxiliary fuse carriers with snap fingers and labelled end stops.
    let count = if l.model == 2 { 3 } else { 4 };
    for i in 0..count {
        let x = x_aux + (i as f32 - (count as f32 - 1.) * 0.5) * 25.;
        let a = mm(x, 345., 14.);
        p.rubber.case(Front, a, mm(24., 109., 24.), 0.003, 0xabb9b5);
        strip(&mut p.rubber, a + mm(0., 0., 13.), mm(17., 65., 4.), BLACK);
        p.rubber.turned(
            a + mm(0., 0., 17.),
            Vec3::Y,
            &[(-0.027, 0.007), (0.027, 0.007)],
            STONE,
        );
        for d in [-1., 1.] {
            collar(&mut p.steel, a + mm(0., d * 23., 17.), 7.3, 11., STEEL);
            p.steel.screw(Front, a + mm(0., d * 43., 12.), 0.005);
            let end = if d > 0. { 527. } else { 206. };
            wire(
                &mut p.rubber,
                &[
                    a + mm(0., d * 52., 0.),
                    a + mm(0., d * 70., 8.),
                    mm(x, end - d * 13., 15.),
                    mm(x, end + d * 4., 9.),
                ],
                3.,
                [ORANGE, BLACK, BLUE, GRAPHITE][i],
            );
        }
        collar(
            &mut p.rubber,
            a + mm(0., -7., 17.),
            7.3,
            4.,
            if i == 0 { ORANGE } else { GREEN },
        );
    }
    mark(&mut g.ink, mm(x_aux, 544., 19.), 98., 23., 1);
    let aux = mm(x_aux, 440., 26.);
    p.rubber.case(Front, aux, mm(75., 25., 8.), 0.002, GRAPHITE);
    mark(&mut g.ink, aux + mm(0., 0., 4.4), 71., 19., 23);

    // Tinned earth bar with captive hardware and a jacket tracer.
    let x = w * 0.5 - 69.;
    let bus = mm(x, 113., 15.);
    p.rubber.case(
        Front,
        bus - mm(0., 0., 8.),
        mm(114., 38., 14.),
        0.004,
        BLACK,
    );
    strip(&mut p.steel, bus, mm(100., 24., 9.), CU);
    for i in 0..4 {
        let pin = bus + mm(i as f32 * 23. - 34.5, 0., 7.);
        p.steel.screw(Front, pin, 0.007);
        let d = if i % 2 == 0 { 1. } else { -1. };
        if d < 0. {
            collar(
                &mut p.rubber,
                mm((pin.x * 1000.) + 6., 47., 12.),
                7.,
                14.,
                BLACK,
            );
        }
        wire(
            &mut p.rubber,
            &[
                pin,
                pin + mm(0., d * 17., -1.),
                pin + mm(6., d * 34., -4.),
                pin + mm(6., d * 61., -5.),
                pin + mm(6., d * 74., -12.),
            ],
            4.2,
            GREEN,
        );
        for j in [43., 51.] {
            collar(&mut p.rubber, pin + mm(6., d * j, -4.), 4.6, 4., 0xf5cd49);
        }
    }
    mark(&mut g.ink, mm(x, 191., 19.), 57., 23., 11);
}

fn branches(l: Layout, g: &mut Group) {
    let p = &mut g.parts;
    for i in 0..l.modules() {
        let x = l.branch(i).x * 1000.;
        let a = mm(x, 758., 12.);
        p.rubber.case(Front, a, mm(109., 167., 22.), 0.006, BLACK);
        p.rubber
            .case(Front, a + mm(0., 0., 9.), mm(103., 158., 8.), 0.005, STONE);
        let bed = a + mm(-6., 0., 13.);
        p.rubber.case(Front, bed, mm(77., 74., 5.), 0.004, GRAPHITE);
        for j in -4..=4 {
            let c = if j == 4 {
                GREEN
            } else if j == 0 {
                0xba4635
            } else {
                0x525e65
            };
            strip(
                &mut p.rubber,
                bed + mm(0., j as f32 * 7.8, 2.7),
                mm(65., 2.6, 1.8),
                c,
            );
        }
        for (id, dy) in [(20, 50.), (21, -50.)] {
            mark(&mut g.ink, a + mm(-6., dy, 13.6), 74., 17., id);
        }
        for d in [-1., 1.] {
            for dx in [-40., 40.] {
                p.steel.screw(Front, a + mm(dx, d * 64., 13.), 0.0048);
            }
            for j in [-1_f32, 0., 1.] {
                let lead = mm(x + j * 26., 758. + d * 78., 12.);
                wire(
                    &mut p.rubber,
                    &[
                        lead,
                        lead + mm(0., d * 15., 7.),
                        lead + mm(0., d * 39., 8.),
                        lead + mm(j * 4., d * 70., 6.),
                        mm(x + j * 30., if d < 0. { 565. } else { 923. }, 13.),
                        mm(x + j * 30., if d < 0. { 551. } else { 945. }, 8.),
                    ],
                    if matches!(l.model, 4 | MCS) { 8. } else { 6.3 },
                    if j == 0. {
                        ORANGE
                    } else if j < 0. {
                        BLACK
                    } else {
                        0x657580
                    },
                );
                collar(&mut p.steel, lead + mm(0., d * 26., 7.4), 8.5, 10., STEEL);
                collar(&mut p.rubber, lead + mm(0., d * 39., 7.7), 8.4, 6., STONE);
            }
        }
        let badge = a + mm(0., -135., 25.);
        p.steel
            .case(Front, badge, mm(84., 42., 6.), 0.004, 0x525e62);
        mark(&mut g.ink, badge + mm(0., 0., 3.4), 77., 36., 4 + i);
        for (j, colour) in [GREEN, 0xcf4633, GRAPHITE].into_iter().enumerate() {
            let q = a + mm(40., 23. - j as f32 * 23., 14.);
            stamp(&mut p.rubber, Front, q, 0.007, 0.016, colour);
        }
    }
}

// A skeleton guard keeps the state and number of each branch visible.
fn guard(l: Layout) -> Group {
    let mut g = Group::new(Joint::Guard, Some(Part::Guard));
    let b = &mut g.parts.steel;
    let w = if l.modules() == 2 { 263. } else { 390. };
    for y in [0., -167.] {
        b.case(Front, mm(0., y, 0.), mm(w, 18., 6.), 0.003, 0x81959d);
    }
    for i in 0..=l.modules() {
        let x = (i as f32 - 0.5 * l.modules() as f32) * 127.;
        strip(b, mm(x, -84., -1.), mm(11., 163., 5.), 0x7b898c);
    }
    for s in [-1_f32, 1.] {
        let x = s * (w * 0.5 - 33.);
        b.turned(
            mm(x, 2., -1.),
            Vec3::X,
            &[(-0.026, 0.005), (0.026, 0.005)],
            STEEL,
        );
        b.screw(Front, mm(x, -168., 3.), 0.004);
    }
    b.case(Front, mm(0., -166., 0.), mm(185., 37., 7.), 0.005, GRAPHITE);
    g.ink
        .decal(Front, mm(0., -166., 3.7), 0.180, 0.034, [0, 832, 512, 96]);
    g.ink
        .decal(Rear, mm(0., -166., -3.7), 0.180, 0.034, [0, 832, 512, 96]);
    // The back of the strip is viewed after the hinge has gone past vertical.
    g.ink.uvs[4..].rotate_left(2);
    g
}

fn lever(i: usize) -> Group {
    let mut g = Group::new(Joint::Branch(i), Some(Part::Branch(i)));
    let b = &mut g.parts.steel;
    b.case(Front, mm(-6., 0., 6.), mm(52., 13., 17.), 0.003, BLACK);
    b.case(Front, mm(-6., 0., 14.), mm(66., 19., 9.), 0.004, AMBER);
    for j in -5..=5 {
        strip(
            b,
            mm(-6. + j as f32 * 5., 0., 18.6),
            mm(2., 13., 1.1),
            0xffcf78,
        );
    }
    b.case(Front, mm(30., 0., 8.), mm(11., 6., 10.), 0.001, 0x1f3443);
    g
}

/// Compact has a short twin-contactor bank. Stack carries raised copper
/// links, Media trades the second outlet for a display controller, and
/// Flow adds an exchanger with a pump and two coolant circuits.
fn output(l: Layout, g: &mut Group) {
    let deck = (l.top - l.bottom) * 1000. / l.k - 136.;
    let mid = if l.model == 2 { 86. } else { 113. };
    for i in 0..if dual(l.model) { 2 } else { 1 } {
        let x = if i == 0 { -mid } else { mid };
        let p = &mut g.parts;
        let a = mm(x, 1070., 14.);
        p.rubber.case(Front, a, mm(123., 112., 25.), 0.005, BLACK);
        p.steel.case(
            Front,
            a + mm(0., 0., 12.),
            mm(112., 99., 10.),
            0.004,
            0x7e929a,
        );
        for d in [-1_f32, 1.] {
            let dx = 31. * d;
            let c = if d < 0. { BLACK } else { ORANGE };
            let r = if matches!(l.model, 4 | MCS) { 10. } else { 8. };
            let base = a + mm(dx, 0., 15.);
            p.rubber.turned(
                base,
                Vec3::Z,
                &[(0., 0.027), (0.008, 0.027), (0.011, 0.025)],
                0x23313a,
            );
            // A captured cap with two small moulded notches. Its mounting
            // screws and witness mark stay fixed to the contactor body.
            p.rubber
                .turned(base, Vec3::Z, &[(0.011, 0.021), (0.014, 0.019)], STONE);
            p.steel.bore(
                base,
                Vec3::Z,
                &[
                    (0.0105, 0.0235),
                    (0.012, 0.0235),
                    (0.012, 0.0215),
                    (0.0105, 0.0215),
                ],
                STEEL,
            );
            for s in [-1., 1.] {
                strip(
                    &mut p.steel,
                    base + mm(s * 13., 0., 14.),
                    mm(2., 7., 1.),
                    0x7f8d8f,
                );
            }
            stamp(
                &mut p.rubber,
                Front,
                base + mm(0., 11., 14.3),
                0.009,
                0.003,
                c,
            );
            p.steel.screw(Front, base + mm(0., 0., 14.1), 0.006);
            for i in [-1., 1.] {
                strip(
                    &mut p.rubber,
                    base + mm(0., i * 29., 2.),
                    mm(24., 2., 3.),
                    BLACK,
                );
            }
            for sign in [-1., 1.] {
                let dy = sign * 37.;
                let end = base + mm(0., dy, 1.);
                strip(&mut p.steel, end, mm(25., 20., 6.), CU);
                p.steel.screw(Front, end + mm(0., 0., 4.), 0.007);
            }
            wire(
                &mut p.rubber,
                &[
                    a + mm(dx, -44., 2.),
                    a + mm(dx, -56., 8.),
                    a + mm(dx, -74., 10.),
                    a + mm(dx - d * 10., -93., 7.),
                    a + mm(dx - d * 10., -113., -3.),
                ],
                r,
                c,
            );
            collar(&mut p.steel, a + mm(dx, -67., 10.), r + 1., 13., STEEL);
            let rise = match l.model {
                4 => 114.,
                5 => 210.,
                // Match the height of the staggered taps on the center spine.
                _ if d < 0. => 179.,
                _ => 211.,
            };
            let end = a + mm(dx, rise, -6.);
            if l.model == 3 {
                // The wide paired cabinet uses flat links under insulated boots.
                strip(
                    &mut p.steel,
                    a + mm(dx, (rise + 39.) / 2., -1.),
                    mm(22., rise - 39., 7.),
                    CU,
                );
                strip(&mut p.rubber, a + mm(dx, 106., -1.), mm(24., 68., 9.), c);
                p.rubber
                    .case(Front, end, mm(39., 45., 28.), 0.004, 0x263946);
                p.steel.screw(Front, end + mm(0., 0., 15.), 0.008);
            } else {
                wire(
                    &mut p.rubber,
                    &[
                        a + mm(dx, 43., 1.),
                        a + mm(dx, 53., 6.),
                        a + mm(dx, 67., 8.),
                        a + mm(dx, rise - 25., 8.),
                        end + mm(0., -12., 10.),
                        end,
                    ],
                    r,
                    c,
                );
                collar(&mut p.steel, a + mm(dx, 66., 8.), r + 2., 12., STEEL);
                if !matches!(l.model, 4 | MCS) {
                    p.rubber.case(
                        Front,
                        end + mm(0., -3., 6.),
                        mm(31., 34., 24.),
                        0.005,
                        GRAPHITE,
                    );
                    p.steel.screw(Front, end + mm(0., 0., 18.), 0.006);
                    collar(
                        &mut p.rubber,
                        a + mm(dx, rise - 26., 8.),
                        r + 1.4,
                        9.,
                        GRAPHITE,
                    );
                }
            }
            if matches!(l.model, 2 | 3) {
                // Each tier leaves the center bar behind the uprights,
                // picking up its own boot at the end of the bend.
                let start = d * 13.;
                let span = x + dx - start;
                let tie = mm(start + 0.5 * span, 1070. + rise, 5.);
                strip(&mut p.steel, tie, mm(span.abs(), 14., 6.), CU);
                strip(&mut p.rubber, tie, mm(span.abs() - 22., 16., 7.), c);
                strip(
                    &mut p.steel,
                    mm(start, 1070. + rise, 16.),
                    mm(13., 12., 24.),
                    CU,
                );
            }
        }
        sense_lead(p, a, x.signum());
        let header = a + mm(0., 104., 17.);
        p.rubber
            .case(Front, header, mm(131., 35., 7.), 0.004, GRAPHITE);
        mark(&mut g.ink, header + mm(0., 0., 4.), 116., 27., 14 + i);
        if !matches!(l.model, 4 | MCS) {
            let q = mm(x, deck - 26., 15.);
            p.steel.case(Front, q, mm(126., 48., 22.), 0.004, 0x9aabaf);
            for j in -7..=7 {
                strip(
                    &mut p.rubber,
                    q + mm(j as f32 * 7., 0., 12.),
                    mm(3., 35., 4.),
                    GRAPHITE,
                );
            }
        }
    }
    mark(&mut g.ink, mm(-mid, 951., 19.), 105., 23., 2);
    if matches!(l.model, 4 | MCS) {
        liquid(g, deck);
    } else if l.model == 5 {
        media(g, mid);
    } else {
        let p = &mut g.parts;
        let centre = mm(0., 1217., 14.);
        p.rubber
            .case(Front, centre, mm(57., 182., 25.), 0.004, GRAPHITE);
        for d in [-1., 1.] {
            let a = centre + mm(d * 13., 0., 13.);
            strip(&mut p.steel, a, mm(17., 152., 5.), CU);
            for j in -2..=2 {
                p.steel.screw(Front, a + mm(0., j as f32 * 32., 3.), 0.0055);
            }
        }
        mark(&mut g.ink, centre + mm(0., 0., 19.), 51., 19., 7);
    }
}

/// A small plug on the outside cheek of each contactor carries a
/// paired signal lead back into the loom below the tray.
fn sense_lead(p: &mut Parts, a: Vec3, side: f32) {
    let at = |x: f32, y, z| a + mm(x * side, y, z);
    p.rubber
        .case(Front, at(64., -15., 3.), mm(18., 33., 18.), 0.003, GRAPHITE);
    strip(&mut p.steel, at(65., -23., 13.), mm(14., 14., 4.), STEEL);
    strip(&mut p.rubber, at(65., -19., 15.), mm(8., 3., 2.), BLACK);
    for sign in [-1., 1.] {
        let x = 65. + 2.3 * sign;
        wire(
            &mut p.rubber,
            &[
                at(x, -29., 10.),
                at(x, -38., 12.),
                at(x + 4., -55., 14.),
                at(x + 2., -69., 12.),
                at(x - 12., -83., 9.),
                at(x - 16., -96., 1.),
                at(x - 16., -113., -9.),
            ],
            1.9,
            if sign < 0. { BLUE } else { STONE },
        );
    }
    strip(&mut p.rubber, at(69., -56., 14.), mm(12., 5., 6.), BLACK);
    strip(&mut p.steel, at(49., -94., 1.), mm(12., 8., 8.), 0x83969a);
}

fn liquid(g: &mut Group, top: f32) {
    let p = &mut g.parts;
    let y = (1200. + top) * 0.5;
    let a = mm(0., y, 15.);
    let h = top - 1210.;
    p.rubber.case(Front, a, mm(443., h, 24.), 0.008, BLACK);
    // Wide radiator with staggered cooling fins and a central manifold.
    for i in 0..50 {
        let x = (i as f32 - 24.5) * 8.;
        strip(
            &mut p.steel,
            a + mm(x, 0., 13.),
            mm(2.6, h - 12., 11.),
            0x789297,
        );
    }
    for d in [-1., 1.] {
        let x = d * 164.;
        let c = if d < 0. { 0xbe5d38 } else { BLUE };
        wire(
            &mut p.rubber,
            &[
                mm(x, 1185., 2.),
                mm(x, 1197., 26.),
                mm(x, 1210., 41.),
                mm(x, top - 51., 44.),
                mm(x - d * 5., top - 32., 44.),
                mm(x - d * 19., top - 23., 44.),
                mm(d * 57., top - 23., 44.),
                mm(d * 33., top - 35., 43.),
                a + mm(0., 0., 26.),
            ],
            11.,
            c,
        );
        for q in [1233., top - 72.] {
            collar(&mut p.steel, mm(x, q, 43.), 13.7, 22., STEEL);
            collar(&mut p.rubber, mm(x, q, 43.), 14., 3., BLACK);
        }
        // Sleeve and crimp bands hold the hose where it turns into
        // the pump. The mounting ear wraps around the radiator edge.
        for k in 0..3 {
            let at = mm(d * (85. + k as f32 * 5.), top - 23., 44.);
            p.steel
                .bore(at, Vec3::X, &[(-0.0014, 0.0125), (0.0014, 0.0125)], STEEL);
        }
        for h in [1226., top - 68.] {
            strip(
                &mut p.steel,
                mm(d * 192., h, 32.),
                mm(46., 18., 6.),
                0x9aabac,
            );
            p.steel.screw(Front, mm(d * 196., h, 35.2), 0.006);
        }
        let mark_at = a + mm(d * 96., -7., 23.);
        p.rubber
            .case(Front, mark_at, mm(89., 27., 6.), 0.002, BLACK);
        mark(
            &mut g.ink,
            mark_at + mm(0., 0., 3.4),
            82.,
            21.,
            if d < 0. { 17 } else { 18 },
        );
        // Return hose enters the side chase through a pressed ferrule.
        let x = d * 208.;
        wire(
            &mut p.rubber,
            &[
                mm(x, 1030., 5.),
                mm(x, 1040., 20.),
                mm(x, 1051., 25.),
                mm(x, 1200., 25.),
                mm(x, 1217., 28.),
                mm(d * 170., 1230., 38.),
            ],
            8.5,
            BLACK,
        );
        for q in [1068., 1177.] {
            collar(&mut p.steel, mm(x, q, 25.), 10.7, 17., STEEL);
        }
    }
    p.steel.turned(
        a,
        Vec3::Z,
        &[(0., 0.057), (0.031, 0.057), (0.035, 0.052)],
        0x89959c,
    );
    p.rubber
        .turned(a, Vec3::Z, &[(0.035, 0.043), (0.041, 0.042)], 0x1a3540);
    p.glass
        .turned(a, Vec3::Z, &[(0.041, 0.033), (0.044, 0.030)], 0x51b7bb);
    p.steel.bore(
        a,
        Vec3::Z,
        &[
            (0.040, 0.037),
            (0.043, 0.036),
            (0.043, 0.034),
            (0.041, 0.033),
        ],
        STEEL,
    );
    for j in 0..8 {
        let (s, c) = (j as f32 * TAU / 8.).sin_cos();
        p.steel.screw(Front, a + mm(c * 48., s * 48., 36.), 0.004);
    }
    mark(&mut g.ink, a + mm(0., 0., 45.), 57., 19., 16);
    mark(&mut g.ink, mm(113., 951., 19.), 113., 24., 12);
}

fn media(g: &mut Group, mid: f32) {
    let p = &mut g.parts;
    let a = mm(mid, 1158., 13.);
    p.steel.case(Front, a, mm(196., 304., 23.), 0.006, 0x9aa3a1);
    let pcb = a + mm(0., 0., 15.);
    p.rubber
        .case(Front, pcb, mm(179., 285., 9.), 0.003, 0x174b49);
    // Separate ribbon headers, processor, memory and RF shields.
    for x in [-76., 76.] {
        for y in [-126., 126.] {
            p.steel.screw(Front, pcb + mm(x, y, 5.), 0.005);
        }
        for i in 0..8 {
            strip(
                &mut p.steel,
                pcb + mm(x * 0.87, 87. - i as f32 * 22., 6.),
                mm(11., 9., 4.),
                0xcdb47e,
            );
        }
    }
    for j in 0..15 {
        let x = (j as f32 - 7.) * 6.;
        stamp(
            &mut p.steel,
            Front,
            pcb + mm(x, 16., 4.7),
            0.001,
            0.201,
            0x97864a,
        );
    }
    // A keyed configuration switch and soldered passives distinguish
    // the media board from the general-purpose monitor on the front.
    let block = pcb + mm(0., 122., 8.);
    strip(&mut p.rubber, block, mm(60., 20., 6.), 0x914437);
    for i in 0..8 {
        let x = (i as f32 - 3.5) * 7.;
        strip(&mut p.rubber, block + mm(x, 0., 3.), mm(5., 14., 2.), BLACK);
        let pos = if matches!(i, 0 | 1 | 5 | 7) { 3. } else { -3. };
        strip(&mut p.steel, block + mm(x, pos, 5.), mm(4., 6., 3.), STONE);
    }
    for sign in [-1., 1.] {
        for i in 0..8 {
            let y = 76. - 22. * i as f32;
            let at = pcb + mm(66. * sign, y, 5.);
            strip(&mut p.rubber, at, mm(9., 6., 3.), GRAPHITE);
            for s in [-1., 1.] {
                strip(
                    &mut p.steel,
                    at + mm(5. * s, 0., 0.),
                    mm(2., 6., 3.5),
                    STEEL,
                );
            }
            stamp(
                &mut p.steel,
                Front,
                pcb + mm(56. * sign, y + 11., 4.8),
                0.018,
                0.0015,
                0xa08d5a,
            );
        }
    }
    let sink = pcb + mm(0., 47., 9.);
    p.steel
        .case(Front, sink, mm(95., 112., 12.), 0.003, 0xb0bfc2);
    for i in -7..=7 {
        strip(
            &mut p.steel,
            sink + mm(i as f32 * 6., 0., 9.),
            mm(3., 104., 10.),
            0x677b86,
        );
    }
    for dx in [-33., 33.] {
        let plug = pcb + mm(dx, -99., 8.);
        p.steel.case(Front, plug, mm(47., 26., 13.), 0.003, STEEL);
        strip(
            &mut p.rubber,
            plug + mm(0., 0., 8.),
            mm(38., 17., 6.),
            BLACK,
        );
        for j in -2..=2 {
            let a = plug + mm(j as f32 * 5., 0., 8.);
            wire(
                &mut p.rubber,
                &[
                    a,
                    a + mm(0., -8., 13.),
                    a + mm(0., -20., 17.),
                    a + mm(15., -42., 11.),
                    a + mm(15., -71., -8.),
                    a + mm(15., -100., -25.),
                ],
                2.,
                if j == 0 { ORANGE } else { 0x9bacae },
            );
        }
        p.rubber.case(
            Front,
            pcb + mm(dx, -49., 9.),
            mm(42., 49., 8.),
            0.003,
            BLACK,
        );
    }
    mark(&mut g.ink, sink + mm(0., 0., 15.), 91., 26., 13);
    mark(&mut g.ink, mm(mid, 951., 19.), 112., 24., 19);
}
