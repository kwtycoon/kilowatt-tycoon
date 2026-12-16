//! Shell, mechanical door and its moving electronics.
use super::*;
use Plane::{Front, Rear, Top};

pub(super) fn build(l: Layout, number: usize, rating: f32, groups: &mut Vec<Group>) {
    let mut frame = Group::new(Joint::Frame, None);
    let mut door = Group::new(Joint::Door, Some(Part::Door));
    frame.parts.frame(l.model, true);
    frame.parts.hardware(l.model);
    frame.parts.dock(l.model, 1.);
    if dual(l.model) {
        frame.parts.dock(l.model, -1.);
    }
    walls(l, &mut frame.parts);
    door.parts.service_door(l.model);
    door.parts.front_plate(l.model);
    door.parts.console(l.model, 0, Status::Servicing);
    door.parts.test_socket(l.model);
    instruments::face_label(&mut door.parts.labels, l.model, number, rating);
    if l.ac {
        frame.parts.rear_hatch(l.model);
        instruments::rear_label(&mut frame.parts.labels, l.model, number);
    } else {
        distribution::build(l, number, groups);
    }
    // The glass remains on the door when isolated. Ink and backlight only
    // appear when the corresponding power state has actually been reached.
    let mut ready = Parts::default();
    ready.console(l.model, 0, Status::Available);
    for (passed, lcd) in [
        (false, std::mem::take(&mut door.parts.lcd)),
        (true, ready.lcd),
    ] {
        let mut screen = Group::new(Joint::Door, None);
        screen.parts.lcd = lcd;
        screen.show = Show::Screen(passed);
        groups.push(screen);
    }
    // A ring on the probe seat shows the last measurement, even with
    // the main display unpowered. The assembly travels with the door.
    let (at, k) = instruments::isolation(l.model);
    for passed in [false, true] {
        let mut socket = Group::new(Joint::Door, Some(Part::Isolation));
        socket.show = Show::Isolation(passed);
        socket.parts.led.bore(
            at,
            Vec3::Z,
            &[(0.001 * k, 0.029 * k), (0.001 * k, 0.024 * k)],
            0xffffff,
        );
        groups.push(socket);
    }
    hardware(l, &mut frame, &mut door);
    interior(l, &mut door, number);
    service_card(l, &mut door);
    if l.model == 5 {
        let mut b = Parts::default().into_batches();
        monitor(&mut b);
        let [
            enamel,
            stripes,
            steel,
            rubber,
            glass,
            led,
            labels,
            lcd,
            wrap,
        ] = b;
        let mut screen = Group::new(Joint::Frame, None);
        screen.parts = Parts {
            enamel,
            stripes,
            steel,
            rubber,
            glass,
            led,
            labels,
            lcd,
            wrap,
        };
        groups.push(screen);
    }
    groups.extend([frame, door, latch()]);
}

/// Rolled corners wrap both sides. Only the pedestal has a solid rear.
fn walls(l: Layout, p: &mut Parts) {
    let hw = size(l.model).width * 0.5;
    let r = if l.ac { 0.051 } else { 0.091 };
    let paint = if l.model == 4 { 0xffffff } else { IVORY };
    let outer = if l.model == 4 {
        &mut p.wrap
    } else {
        &mut p.enamel
    };
    let mut prev = None;
    for (q, (x, z)) in [(-1., 1.), (-1., -1.), (1., -1.), (1., 1.)]
        .into_iter()
        .enumerate()
    {
        if q == 2 && !l.ac {
            prev = None;
        }
        for i in 0..=12 {
            let angle = (1. + q as f32 + i as f32 / 12.) * FRAC_PI_2;
            let (s, c) = angle.sin_cos();
            let normal = vec3(c, 0., s);
            let pos = vec3(x * (hw - r), 0., z * (l.front - r)) + normal * r;
            let base = outer.offset();
            for y in [l.bottom, l.top] {
                outer.vertex(pos.with_y(y), normal, tint(paint));
            }
            if let Some(a) = prev {
                outer
                    .indices
                    .extend([a, a + 1, base + 1, a, base + 1, base]);
            }
            prev = Some(base);
        }
    }
    let mid = (l.top + l.bottom) * 0.5;
    let h = l.top - l.bottom;
    let recess = l.width - 0.026;
    // The zinc liner catches the work light along the edge and darkens
    // progressively into the recess even on devices without contact shadows.
    if l.ac {
        p.rubber.case(
            Front,
            vec3(0., mid, -l.front + 0.021),
            vec3(l.width + 0.036, h, 0.028),
            0.008,
            0x26303a,
        );
    }
    for s in [-1., 1.] {
        p.steel.case(
            Top,
            vec3(s * (l.width * 0.5 + 0.004), mid, 0.),
            vec3(0.033, h - 0.014, 2. * l.front - 0.025),
            0.006,
            0x737f86,
        );
        p.rubber.case(
            Front,
            vec3(s * (l.width * 0.5 - 0.003), mid, l.front - 0.011),
            vec3(0.031, h - 0.018, 0.014),
            0.004,
            0x263038,
        );
        for i in 0..6 {
            let y = l.bottom + 0.048 + (h - 0.096) * i as f32 / 5.;
            p.steel.screw(
                Front,
                vec3(s * (l.width * 0.5 - 0.004), y, l.front - 0.003),
                0.0049,
            );
        }
        p.steel.case(
            Top,
            vec3(0., mid + s * (h * 0.5 - 0.017), 0.),
            vec3(recess + 0.011, 0.019, 2. * l.front - 0.014),
            0.004,
            0x78888b,
        );
    }
    if !l.ac {
        p.rubber.case(
            Front,
            vec3(0., 0.19, l.front + 0.001),
            vec3(l.width, 0.008, 0.009),
            0.001,
            0x242a31,
        );
    }
}

fn hardware(l: Layout, frame: &mut Group, door: &mut Group) {
    let k = l.k;
    let hinge = l.hinge();
    let mid = (l.bottom + l.top) * 0.5;
    let body = &mut frame.parts;
    let leaf = &mut door.parts;
    if l.ac {
        leaf.enamel.case(
            Front,
            vec3(0., mid, l.front - 0.007),
            vec3(l.width, l.top - l.bottom - 0.024, 0.014),
            0.009,
            IVORY,
        );
    }
    // Alternating knuckles, separate mounting plates and captive pin.
    for y in [l.top - 0.066 * k, mid, l.bottom + 0.066 * k] {
        let p = hinge.with_y(y);
        if l.ac && y == mid {
            continue;
        }
        for sign in [-1., 1.] {
            let at = p + vec3(sign * 0.021, 0., -0.004) * k;
            let plate = if sign < 0. {
                &mut body.steel
            } else {
                &mut leaf.steel
            };
            plate.case(Front, at, vec3(0.047, 0.044, 0.016) * k, 0.005, 0xbfc5c5);
            for dy in [-0.011, 0.011] {
                plate.screw(Front, at + vec3(sign * 0.009, dy, 0.008) * k, 0.006 * k);
            }
            let stem = p + Vec3::Y * (0.025 * sign * k);
            body.steel.turned(
                stem,
                Vec3::Y,
                &[
                    (-0.009 * k, 0.008 * k),
                    (-0.007 * k, 0.012 * k),
                    (0.007 * k, 0.012 * k),
                    (0.009 * k, 0.008 * k),
                ],
                0x9facb5,
            );
        }
        leaf.steel.turned(
            p,
            Vec3::Y,
            &[
                (-0.016 * k, 0.009 * k),
                (-0.014 * k, 0.012 * k),
                (0.014 * k, 0.012 * k),
                (0.016 * k, 0.009 * k),
            ],
            0xd4dcdf,
        );
        body.steel.turned(
            p,
            Vec3::Y,
            &[(-0.036 * k, 0.006 * k), (0.036 * k, 0.006 * k)],
            0x4d555e,
        );
    }
    leaf.rubber.case(
        Front,
        l.latch() + vec3(0., -0.036, -0.009) * k,
        vec3(0.043, 0.123, 0.018) * k,
        0.011,
        0x161b20,
    );
    leaf.steel.turned(
        l.latch(),
        Vec3::Z,
        &[
            (-0.005 * k, 0.019 * k),
            (0.006 * k, 0.019 * k),
            (0.008 * k, 0.015 * k),
        ],
        0x849194,
    );
    // Visible second set of stops on the reveal when the door swings open.
    for y in [l.bottom + 0.109 * k, l.top - 0.11 * k] {
        let p = vec3(l.width * 0.5 - 0.01, y, l.front - 0.015);
        body.steel
            .case(Front, p, vec3(0.019, 0.052, 0.019), 0.004, 0x89989a);
        body.rubber.case(
            Front,
            p + Vec3::Z * 0.01,
            vec3(0.008, 0.023, 0.002),
            0.0016,
            BLACK,
        );
    }
}

fn latch() -> Group {
    let mut g = Group::new(Joint::Latch, Some(Part::Door));
    let b = &mut g.parts;
    b.steel.case(
        Front,
        vec3(0., -0.036, 0.012),
        vec3(0.029, 0.100, 0.016),
        0.013,
        0x9b9f9c,
    );
    b.rubber.case(
        Front,
        vec3(0., -0.048, 0.020),
        vec3(0.023, 0.067, 0.010),
        0.009,
        0x172028,
    );
    b.steel.turned(
        Vec3::Z * 0.020,
        Vec3::Z,
        &[(0., 0.011), (0.004, 0.011), (0.006, 0.009)],
        0xddd6ca,
    );
    b.rubber.case(
        Front,
        Vec3::Z * 0.026,
        vec3(0.004, 0.014, 0.001),
        0.0005,
        BLACK,
    );
    for i in 0..6 {
        b.rubber.case(
            Front,
            vec3(0., -0.032 - i as f32 * 0.006, 0.025),
            vec3(0.021, 0.002, 0.002),
            0.0006,
            0x5a6672,
        );
    }
    g.accent.case(
        Front,
        vec3(0., -0.075, 0.025),
        vec3(0.017, 0.006, 0.002),
        0.001,
        0xffffff,
    );
    // Square drive and tongue inside the door.
    b.steel.turned(
        Vec3::ZERO,
        Vec3::NEG_Z,
        &[(0., 0.007), (0.063, 0.007)],
        0xa8a5a0,
    );
    b.steel.case(
        Rear,
        vec3(0.019, 0., -0.061),
        vec3(0.061, 0.017, 0.006),
        0.004,
        0x949fa3,
    );
    b.steel.screw(Rear, Vec3::NEG_Z * 0.065, 0.005);
    g.accent.case(
        Rear,
        vec3(0.025, 0., -0.065),
        vec3(0.03, 0.01, 0.002),
        0.001,
        0xffffff,
    );
    g
}

fn display(l: Layout) -> Vec3 {
    vec3(
        -0.012,
        if l.ac { 1.238 } else { 1.299 },
        l.front - if l.ac { 0.027 } else { 0.037 },
    )
}

fn interior(l: Layout, door: &mut Group, number: usize) {
    let k = l.k;
    let p = &mut door.parts;
    let h = l.top - l.bottom;
    let mid = (l.top + l.bottom) * 0.5;
    let w = l.width;
    let back = l.front - 0.014;
    p.steel.case(
        Rear,
        vec3(0., mid, back + 0.001),
        vec3(w - 0.007, h - 0.044, 0.005),
        0.009,
        0xa9b4b3,
    );
    for sign in [-1., 1.] {
        // Raised perimeter seal and its formed carrier.
        let rail = vec3(sign * (w * 0.5 - 0.013), mid, back - 0.004);
        p.rubber
            .case(Rear, rail, vec3(0.011, h - 0.061, 0.008), 0.004, 0x2d343a);
        p.steel.case(
            Rear,
            rail - Vec3::X * sign * 0.012,
            vec3(0.003, h - 0.102, 0.007),
            0.001,
            0xd2d6d7,
        );
        p.rubber.case(
            Rear,
            vec3(0., mid + sign * (h * 0.5 - 0.034), back - 0.004),
            vec3(w - 0.018, 0.012, 0.008),
            0.004,
            0x2d343a,
        );
    }
    let display = display(l);
    let base = display + Vec3::Z * 0.018;
    p.steel.case(
        Rear,
        base,
        vec3(0.356 * k, 0.241 * k, 0.014),
        0.009,
        0x7c898d,
    );
    p.rubber.case(
        Rear,
        display,
        vec3(0.336 * k, 0.229 * k, 0.035),
        0.012,
        0x263240,
    );
    let label = display - Vec3::Z * 0.018;
    for side in [-1., 1.] {
        for row in [-1., 1.] {
            p.steel.screw(
                Rear,
                label + vec3(0.153 * side, 0.098 * row, 0.) * k,
                0.005 * k,
            );
        }
    }
    // A real fin stack on the back of the LCD. Its shadow and reflected
    // highlights move with the same hinge as the glass on the outside.
    for i in -17..=17 {
        p.steel.case(
            Rear,
            label + vec3(i as f32 * 0.0076, 0.026, -0.005) * k,
            vec3(0.0039, 0.119, 0.012) * k,
            0.0016,
            0x526370,
        );
    }
    door.ink.decal(
        Rear,
        label + vec3(0.075, -0.068, -0.001) * k,
        0.111 * k,
        0.041 * k,
        [256, 96, 256, 96],
    );
    let reader = display + vec3(0.044, -0.246, 0.) * k;
    p.rubber
        .case(Rear, reader, vec3(0.147, 0.104, 0.033) * k, 0.009, 0x253342);
    p.glass.case(
        Rear,
        reader - Vec3::Z * 0.017 * k,
        vec3(0.121, 0.080, 0.009) * k,
        0.005,
        0x127671,
    );
    door.ink.decal(
        Rear,
        reader - Vec3::Z * 0.022 * k,
        0.09 * k,
        0.034 * k,
        [512, 96, 256, 96],
    );
    for (a, b) in [
        (vec3(-0.04, -0.075, -0.017), vec3(0.02, -0.201, -0.012)),
        (vec3(-0.123, -0.074, -0.016), vec3(-0.011, -0.258, -0.012)),
    ] {
        let start = display + a * k;
        let end = display + b * k;
        let inset = vec3(-0.061, -0.031, -0.004) * k;
        for stop in [start, end] {
            p.steel
                .case(Rear, stop, vec3(0.036, 0.019, 0.009) * k, 0.003, 0x9daba9);
            p.rubber.case(
                Rear,
                stop - Vec3::Z * 0.004 * k,
                vec3(0.025, 0.014, 0.004) * k,
                0.002,
                0x182326,
            );
        }
        let points = [
            start,
            start + vec3(-0.004, -0.027, -0.013) * k,
            start.lerp(end, 0.55) + inset,
            end + vec3(-0.029, -0.014, -0.008) * k,
            end,
        ];
        p.rubber.tube(&points.map(|at| (at, 0.0055 * k)), 0x101a23);
    }
    if l.ac {
        return;
    }
    let lower = vec3(0., l.bottom + 0.280, back - 0.010);
    p.steel
        .case(Rear, lower, vec3(w - 0.117, 0.232, 0.017), 0.005, 0x899696);
    p.rubber.case(
        Rear,
        lower - Vec3::Z * 0.009,
        vec3(w - 0.137, 0.217, 0.003),
        0.002,
        0x27343a,
    );
    p.steel
        .louvres(Rear, lower + vec3(0., -0.107, -0.010), w - 0.151, 8);
    let plate = vec3(0., l.bottom + 0.094, back - 0.002);
    p.rubber
        .case(Rear, plate, vec3(0.287, 0.080, 0.002), 0.003, 0xe9e7de);
    p.labels.number(
        Rear,
        plate + vec3(0.093, 0., -0.0015),
        &format!("{number:02}"),
        0.061,
        0.046,
        BLACK,
    );
    door.ink.decal(
        Rear,
        plate + vec3(-0.032, 0., -0.0015),
        0.182,
        0.068,
        [0, 736, 256, 96],
    );
    // Back of the mushroom button and a retained link to the reader.
    let button = vec3(
        if l.model == 2 { -0.111 } else { -0.151 },
        0.626,
        back - 0.007,
    );
    p.steel.turned(
        button,
        Vec3::NEG_Z,
        &[(-0.006, 0.031), (0., 0.031), (0.004, 0.025)],
        0x586165,
    );
    p.rubber.case(
        Rear,
        button - Vec3::Z * 0.011,
        vec3(0.043, 0.058, 0.014),
        0.003,
        0x282e34,
    );
    for i in [0., 1.] {
        let offset = i * 0.009;
        let pt = button + vec3(offset, 0.017, -0.011);
        let pts = [
            pt,
            pt + vec3(0., 0.037, 0.),
            vec3(pt.x, 0.827, back - 0.023),
            vec3(pt.x + 0.019, reader.y - 0.041 - offset, back - 0.023),
            vec3(reader.x - 0.044, reader.y - 0.021 - offset, back - 0.021),
        ];
        p.rubber.tube(
            &pts.map(|pt| (pt, 0.003)),
            if i == 0. { 0x783a30 } else { 0x2b3439 },
        );
    }
    for y in [0.79, 0.93] {
        p.steel.case(
            Rear,
            vec3(button.x + 0.006, y, back - 0.022),
            vec3(0.028, 0.008, 0.017),
            0.003,
            0xccccc1,
        );
    }
}

/// Fold a fixed length of corrugated conduit behind the screen. The
/// moving grommet and the parked controller define the end tangents.
/// Solve for the drop at the return bend, so the service loop pays out
/// as the door swings rather than stretching the material.
pub(super) fn loom(l: Layout, opening: f32) -> [Vec3; 65] {
    let k = l.k;
    let leaf = l.door(opening);
    let a = l.controller() + vec3(-0.154, -0.06, 0.036) * k;
    let b = leaf
        .transform_point(display(l) + vec3(if l.ac { -0.185 } else { -0.122 }, -0.094, -0.015) * k);
    let t = ((opening - 0.15) / 0.85).clamp(0., 1.);
    // The tall cabinet's top drawer crosses the return loop. Bias the
    // flexible lead outboard as the door opens so its sleeve clears the
    // flange throughout extraction, with the same stock length.
    let guide = if l.model == 4 { 0.064 * t * t } else { 0. };
    let p = a + vec3(-0.040 - guide, -0.217, 0.016 + 0.121 * t) * k;
    let free = b + leaf.rotation * (vec3(-0.035, 0., -0.026) * k);
    let path = |u: f32, drop: f32| {
        let v = 1. - u;
        let q = free - Vec3::Y * (drop * k);
        a * (v * v * v) + p * (3. * u * v * v) + q * (3. * u * u * v) + b * (u * u * u)
    };
    let stock = match l.model {
        1 => 0.264,
        2 => 0.423,
        4 => 0.677,
        _ => 0.604,
    };
    let (mut lo, mut hi) = (0.01, 0.31);
    for _ in 0..10 {
        let trial = (lo + hi) * 0.5;
        let mut prev = a;
        let mut dist = 0.;
        for i in 1..=24 {
            let next = path(i as f32 / 24., trial);
            dist += prev.distance(next);
            prev = next;
        }
        if dist < stock {
            lo = trial;
        } else {
            hi = trial;
        }
    }
    std::array::from_fn(|i| path(i as f32 / 64., (lo + hi) * 0.5))
}

pub(super) fn harness(l: Layout, opening: f32) -> Mesh {
    let k = l.k;
    let curve = loom(l, opening);
    let (a, b) = (curve[0], curve[64]);
    // Resample by distance to keep the ribs evenly spaced around bends.
    let mut arc = [0.; 65];
    for i in 1..curve.len() {
        arc[i] = arc[i - 1] + curve[i - 1].distance(curve[i]);
    }
    let count: usize = if l.ac { 34 } else { 66 };
    // Two binding sleeves and an identification tracer travel with the
    // material. Their positions use length along the conduit, never Y.
    let band = |i: usize| i.abs_diff(count / 2).min(i.abs_diff(5 * count / 2));
    let mut line = Vec::with_capacity(count * 3 + 1);
    let mut span = 1;
    for j in 0..=count * 3 {
        let d = arc[64] * j as f32 / (3 * count) as f32;
        while span < 64 && arc[span] < d {
            span += 1;
        }
        let u = (d - arc[span - 1]) / (arc[span] - arc[span - 1]).max(0.00001);
        let point = curve[span - 1].lerp(curve[span], u);
        let radius = if band(j) <= 2 {
            0.0126
        } else if j.is_multiple_of(3) {
            0.010
        } else {
            0.0115
        };
        line.push((point, radius * k));
    }
    let mut mesh = Batch::default();
    mesh.tube(&line, 0x333b43);
    let color = |hex| {
        let c = tint(hex);
        [c.red, c.green, c.blue, 1.]
    };
    let tracer = color(match l.model {
        1 => 0x8bb398,
        3 => 0xd89a52,
        4 => 0x4ba1bd,
        5 => 0xc3b59b,
        _ => 0xb78956,
    });
    let alloy = color(0x89979a);
    let tie = color(0xe9cf8f);
    let valley = color(0x171e24);
    let sides = mesh.colors.len() / line.len();
    for (i, ring) in mesh.colors.chunks_exact_mut(sides).enumerate() {
        match band(i) {
            0 | 1 => ring.fill(tie),
            2 => ring.fill(alloy),
            _ => {
                if i.is_multiple_of(3) {
                    ring.fill(valley);
                }
                ring[sides / 4] = tracer;
                ring[3 * sides / 4] = tracer;
            }
        }
    }
    for (point, next) in [(a, curve[1]), (b, curve[63])] {
        mesh.turned(
            point,
            (next - point).normalize_or(Vec3::Y),
            &[
                (-0.006, 0.015 * k),
                (0.003, 0.016 * k),
                (0.006, 0.015 * k),
                (0.013, 0.014 * k),
                (0.016, 0.012 * k),
            ],
            0x77858a,
        );
    }
    let mut result = mesh.finish();
    result.asset_usage = RenderAssetUsages::default();
    result
}

/// Folded illustrated card in the inside door pocket. Its model ID
/// matches the real controller bridge, even after repainting the shell.
fn service_card(l: Layout, door: &mut Group) {
    let k = l.k;
    let a = if l.ac {
        vec3(0., 0.930, l.front - 0.018)
    } else {
        vec3(0.028, 0.783, l.front - 0.018)
    };
    let v = |x, y, z| a + Rear.map(x, y, z) * k;
    let p = &mut door.parts;
    p.rubber.case(
        Rear,
        v(0., 0., 0.),
        vec3(0.224, 0.145, 0.004) * k,
        0.006,
        0x364249,
    );
    p.steel.case(
        Rear,
        v(0., -0.001, 0.002),
        vec3(0.220, 0.139, 0.003) * k,
        0.002,
        0xd5d3c7,
    );
    door.ink.decal(
        Rear,
        v(0., 0., 0.004),
        0.208 * k,
        0.130 * k,
        [256, 480, 256, 160],
    );
    detail::tag(
        &mut door.ink,
        Rear,
        v(0.056, 0.051, 0.0044),
        0.039 * k,
        l.model - 1,
    );
    for sign in [-1_f32, 1.] {
        p.steel.case(
            Rear,
            v(sign * 0.106, -0.017, 0.003),
            vec3(0.014, 0.116, 0.009) * k,
            0.002,
            0x82959a,
        );
        p.steel
            .screw(Rear, v(sign * 0.106, -0.061, 0.0075), 0.005 * k);
    }
    p.steel.case(
        Rear,
        v(0., -0.071, 0.004),
        vec3(0.210, 0.009, 0.007) * k,
        0.002,
        0x718488,
    );
    if l.ac {
        return;
    }
    // Pressed ribs over the display strengthen the wider door leaves.
    let lower = display(l).y + 0.166 * k;
    let top = l.top - 0.088;
    let rows = if l.model == 2 { 2 } else { 3 };
    let width = l.width - 0.111;
    for j in 0..rows {
        let y = lower + (top - lower) * (j as f32 / (rows - 1) as f32);
        let a = vec3(0., y, l.front - 0.017);
        p.steel
            .case(Rear, a, vec3(width, 0.029, 0.008), 0.009, 0x97a5a6);
        p.steel.case(
            Rear,
            a - Vec3::Z * 0.004,
            vec3(width - 0.054, 0.018, 0.007),
            0.008,
            0xbcc6c2,
        );
        for side in [-1_f32, 1.] {
            p.steel.screw(
                Rear,
                a + vec3((width * 0.5 - 0.014) * side, 0., -0.004),
                0.005,
            );
        }
    }
}
