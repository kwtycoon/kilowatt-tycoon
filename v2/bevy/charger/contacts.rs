//! Moulded insulating plates and female contacts. Dimensions are metres.
//! Each socket has an open throat down to its floor at 16 mm. The mating
//! pins project 13 mm into the nose, leaving a clearance behind the leaves.
use super::*;
use std::f32::consts::PI;

const FACE: f32 = 0.00285;
const FRONT: Vec3 = Vec3::NEG_Z;
const WALL: u32 = 0x0e1013;
const TOOL: u32 = 0x85898a;

fn ray(theta: f32) -> Vec2 {
    let (s, c) = ops::sin_cos(theta);
    vec2(c, s)
}

fn darken(rgb: u32, scale: f32) -> u32 {
    let channel = |bit: u32| (((rgb >> bit & 255) as f32 * scale).min(255.) as u32) << bit;
    channel(16) | channel(8) | channel(0)
}

// Split the convex outer outline into a cell for each pin by clipping
// against perpendicular bisectors. This lets us triangulate the annuli
// with actual holes, including the unused L1 and L2 wells on a DC plug.
fn cell(
    outline: &[Vec2],
    pin: usize,
    siblings: std::ops::Range<usize>,
    pins: &[(f32, f32, f32); 7],
) -> Vec<Vec2> {
    let (x, y, _) = pins[pin];
    let center = vec2(x, y);
    let mut shape = outline.iter().map(|p| *p - center).collect::<Vec<_>>();
    for j in siblings {
        if pin == j {
            continue;
        }
        let d = vec2(pins[j].0, pins[j].1) - center;
        let signed = |v: Vec2| v.dot(d) - 0.5 * d.length_squared();
        let mut cut = Vec::with_capacity(shape.len() + 1);
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let (sa, sb) = (signed(a), signed(b));
            if sa <= 0. {
                cut.push(a);
            }
            if (sa < 0. && sb > 0.) || (sa > 0. && sb < 0.) {
                cut.push(a.lerp(b, sa / (sa - sb)));
            }
        }
        shape = cut;
    }
    shape
}

// Match the outside polygon exactly while sampling a round inside edge.
// The small overlap at the inside edge is covered by the moulded chamfer.
fn face(dst: &mut Batch, origin: Vec2, radius: f32, polygon: &[Vec2], color: u32) {
    let first = dst.offset();
    let rgb = tint(color);
    let step = TAU / if dst.macro_lens { 96. } else { 32. };
    let mut pair = |edge: Vec2| {
        let unit = edge.normalize();
        for p in [unit * radius, edge] {
            dst.vertex((origin + p).extend(FACE), FRONT, rgb);
        }
    };
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let start = a.y.atan2(a.x);
        let extent = a.perp_dot(b).atan2(a.dot(b));
        pair(a);
        let mut angle = ((start / step).floor() + 1.) * step;
        while angle < start + extent - 1e-5 {
            let d = ray(angle);
            let t = a.perp_dot(d) / d.perp_dot(b - a);
            if (0.0001..0.9999).contains(&t) {
                pair(a.lerp(b, t));
            }
            angle += step;
        }
    }
    let count = dst.offset() - first;
    for i in (0..count).step_by(2) {
        let a = first + i;
        let b = first + (i + 2) % count;
        dst.indices.extend([a, b, a + 1, b, b + 1, a + 1]);
    }
}

// Flat pressure / polish markings follow the surface tangent. The pale
// edge is a highlight on raised material displaced by the scratch.
fn mark(dst: &mut Batch, p: Vec3, axis: Vec3, normal: Vec3, width: f32, color: u32) {
    let across = normal.cross(axis).normalize_or(Vec3::X) * width * 0.5;
    let a = dst.offset();
    for (point, c) in [
        (p - axis * 0.5, color),
        (p - across, color),
        (p + axis * 0.5, color),
        (p + across, darken(color, 1.3)),
    ] {
        dst.vertex(point, normal, tint(c));
    }
    dst.indices.extend([a, a + 1, a + 2, a, a + 2, a + 3]);
}

fn stamp(dst: &mut Batch, p: Vec2, dir: Vec2, width: f32) {
    // The two strokes of a plus sign overlap, with slightly different
    // heights to preserve a clean face at high magnification.
    let height = if dir.y == 0. { 0.0002 } else { 0.000225 };
    dst.case(
        Plane::Front,
        p.extend(FACE - height * 0.3),
        dir.abs().max(Vec2::splat(width)).extend(height),
        width * 0.24,
        TOOL,
    );
}

fn plate(dst: &mut Batch, low: bool, condition: usize, model: usize) {
    // The round upper shell indexes at twelve o'clock. The oblong lower
    // section has two semicircular lobes centred on the two DC contacts.
    let pins = pins(model);
    let (y, r, e, range) = if model == MCS {
        (0., 0.022, 0., 0..7)
    } else if is_nacs(model) {
        (0., 0.015, 0., 0..5)
    } else if low {
        (-0.064, 0.0195, 0.019, 5..7)
    } else {
        (0., 0.033, 0., 0..5)
    };
    let steps = if dst.macro_lens {
        if low { 48 } else { 64 }
    } else if low {
        12
    } else {
        24
    };
    let mut boundary = Vec::new();
    for side in [1., -1.] {
        let center = vec2(e * side, y);
        for i in 0..=steps {
            if !low && i == steps {
                continue;
            }
            let radial = ray((i as f32 / steps as f32 * 2. - 1.) * FRAC_PI_2) * side;
            boundary.push((center, radial));
        }
    }
    if model == MCS || is_nacs(model) {
        // The outward normal selects the furthest of the three rounded
        // corners. The straight segments are tangent to adjoining arcs.
        for (center, normal) in &mut boundary {
            *center = if is_nacs(model) {
                nacs_corner(*normal)
            } else {
                mcs_corner(*normal)
            };
        }
    }
    let outer = |point: &(Vec2, Vec2)| point.0 + point.1 * (r - 0.0016);
    let perimeter = boundary.iter().map(outer).collect::<Vec<_>>();
    let tone = [0x34383b, 0x393c3d, 0x424241, 0x504942, 0x635242][condition];
    for pin in range.clone() {
        let (px, py, pr) = pins[pin];
        face(
            dst,
            vec2(px, py),
            1.315 * pr,
            &cell(&perimeter, pin, range.clone(), pins),
            tone,
        );
    }
    let edge = [0x22262b, 0x303338, 0x434447, 0x666058, 0x8b7962][condition];
    let ring = |dst: &mut Batch, offset: f32, z: f32, fore: f32, color: u32| {
        for &(center, radial) in &boundary {
            let n = radial.extend(-fore).normalize();
            dst.vertex((center + radial * (r - offset)).extend(z), n, tint(color));
        }
    };
    let length = boundary.len() as u32;
    ring(dst, 0.0016, FACE, 3., tone);
    for (off, z, slope, color) in [
        (0.00125, 0.0024, 0.4, edge),
        (0.00064, 0.00252, 1.4, edge),
        (0., 0.0035, 0.38, tone),
        (0., 0.0052, 0., tone),
        (0.00031, 0.0053, 0., WALL),
        (0.00031, 0.0064, 0., WALL),
        (0., 0.0066, 0., tone),
        (0., 0.023, 0., tone),
    ] {
        ring(dst, off, z, slope, color);
        dst.join(length);
    }
    if is_nacs(model) {
        return;
    }
    if model == MCS {
        for side in [-1., 1.] {
            let p = vec2(side * 0.007, 0.009);
            stamp(dst, p, vec2(0.006, 0.), 0.001);
            if side > 0. {
                stamp(dst, p, vec2(0., 0.006), 0.001);
            }
        }
        return;
    }
    if low {
        // Raised polarity marks are legible even with an unpainted housing.
        for side in [-1., 1.] {
            let p = vec2(side * 0.0034, y);
            stamp(dst, p, vec2(0.004, 0.), 0.00086);
            if side > 0. {
                stamp(dst, p, vec2(0., 0.004), 0.00086);
            }
        }
    } else {
        let first = dst.offset();
        for p in [vec2(0., 0.029), vec2(0.0032, 0.024), vec2(-0.0032, 0.024)] {
            dst.vertex(p.extend(FACE - 0.00012), FRONT, tint(0xc2bdb2));
        }
        dst.indices.extend([first, first + 1, first + 2]);
        // Protective-earth mark between the power wells.
        for (dy, w) in [(0., 0.006), (-0.00145, 0.0045), (-0.0029, 0.0027)] {
            stamp(dst, vec2(0., 0.0007 + dy), vec2(w, 0.), 0.00063);
        }
        stamp(dst, vec2(0., 0.0028), vec2(0., 0.0041), 0.00073);
    }
    // A missed insertion scuffs a local patch, not the entire rim. Keep
    // each cluster on solid plastic, clear of all the contact recesses.
    for group in 0..condition * 2 {
        let n = group as f32;
        let side = if low && !group.is_multiple_of(2) {
            -1.
        } else {
            1.
        };
        let angle = if low {
            1.35 * (n * 2.12 + 0.73).cos()
        } else {
            n * 2.17 + 0.79
        };
        let unit = ray(angle) * side;
        let center = vec2(e * side, y) + unit * (r - 0.0037 - 0.0005 * n.sin());
        let tangent = unit.perp() + unit * (0.42 * (n * 2.6).cos());
        for j in 0..3 + group % 4 {
            let seed = n * 45.3 + j as f32 * 4.8;
            let p = center + tangent * 0.0017 * seed.sin() + unit * 0.00095 * (seed * 1.63).cos();
            let axis =
                tangent * (0.0019 + 0.00155 * (seed * 2.4).sin()) + unit * 0.00031 * seed.cos();
            mark(
                dst,
                p.extend(FACE - 0.00005),
                axis.extend(0.),
                FRONT,
                0.00008 + 0.00013 * seed.cos().abs(),
                if j.is_multiple_of(3) {
                    0x252221
                } else {
                    0x847c6b
                },
            );
        }
    }
}

// Radial section of a closed solid. Each station specifies the axial
// distance and the inner & outer radii in multiples of the nominal pin.
type Profile = (f32, f32, f32);

#[derive(Clone, Copy)]
struct Revolve {
    origin: Vec3,
    radius: f32,
    from: f32,
    to: f32,
    steps: u32,
}

impl Revolve {
    fn solid(self, dst: &mut Batch, rows: &[Profile], shade: u32, cut: u32) {
        self.finish(dst, rows, cut, |_, _, _| tint(shade));
    }

    fn finish(
        self,
        dst: &mut Batch,
        rows: &[Profile],
        cut: u32,
        color: impl Fn(f32, f32, bool) -> LinearRgba,
    ) {
        let point =
            |radial: Vec2, z: f32, r: f32| self.origin + (radial * self.radius * r).extend(z);
        let count = self.steps + 1;
        let mut ring = |z: f32, rad: f32, slope: Vec2, inside: bool, first: bool| {
            for i in 0..count {
                let t = i as f32 / self.steps as f32;
                let a = self.from + (self.to - self.from) * t;
                let u = ray(a);
                let n = (u * slope.x).extend(-slope.y);
                dst.vertex(point(u, z, rad), n, color(z, a, inside));
            }
            if !first {
                let row = dst.offset() - count * 2;
                for i in 0..self.steps {
                    let a = row + i;
                    dst.indices
                        .extend([a, a + 1, a + 1 + count, a, a + 1 + count, a + count]);
                }
            }
        };
        // Walk a closed contour from the back of the bore, around the
        // mouth, then down the outer wall. Heights can vary by pole.
        let n = rows.len();
        let at = |i: usize| {
            let (z, a, b) = if i < n { rows[n - i - 1] } else { rows[i - n] };
            vec2(z, (if i < n { a } else { b }) * self.radius)
        };
        for i in 0..2 * n {
            let prev = at(i.saturating_sub(1));
            let curr = at(i);
            let next = at((i + 1).min(2 * n - 1));
            let v = ((curr - prev).normalize_or_zero() + (next - curr).normalize_or_zero())
                .normalize_or(Vec2::X);
            // Force the flat centre of a capped end to face along the
            // axis. Radial normals at r=0 would pinch the reflection.
            let slope = if curr.y == 0. { Vec2::Y } else { v };
            ring(curr.x, curr.y / self.radius, slope, i < n, i == 0);
        }
        let &(z, a, b) = rows.last().unwrap();
        ring(z, b, Vec2::NEG_Y, false, true);
        ring(z, a, Vec2::NEG_Y, false, false);
        if self.to - self.from >= TAU - 0.0001 {
            return;
        }
        if self.to - self.from > 3. {
            self.sawn_edge(dst, rows, cut);
            return;
        }
        // Cross-sectional walls at the saw cuts. Front faces are fully
        // capped, including the narrow gaps between spring fingers.
        for (angle, sign) in [(self.from, -1.), (self.to, 1.)] {
            let radial = ray(angle);
            let normal = (radial.perp() * sign).extend(0.);
            let start = dst.offset();
            for &(z, inner, outer) in rows {
                dst.vertex(point(radial, z, inner), normal, tint(cut));
                dst.vertex(point(radial, z, outer), normal, tint(darken(cut, 0.82)));
            }
            for i in 0..n as u32 - 1 {
                let a = start + 2 * i;
                if sign < 0. {
                    dst.indices.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
                } else {
                    dst.indices.extend([a, a + 3, a + 1, a, a + 2, a + 3]);
                }
            }
        }
    }

    // Densely sample only the two exposed walls of the inspection cut,
    // never the live plug. Shallow parallel tool scores cross the polymer,
    // ferrule and conductor wherever the same saw plane intersects them.
    fn sawn_edge(self, dst: &mut Batch, rows: &[Profile], cut: u32) {
        const STRIP: [f32; 6] = [0., 0.065, 0.31, 0.58, 0.92, 1.];
        let stride = STRIP.len() as u32;
        for side in [-1., 1.] {
            let first = dst.offset();
            let mut row = |z: f32, inner: f32, outer: f32| {
                let start = dst.offset();
                for t in STRIP {
                    let y = side * self.radius * (inner + t * (outer - inner));
                    let p = self.origin + vec3(0., y, z);
                    let u = (p.z - p.y * 0.34) * 1000.;
                    let score = (u * 19.7 + 0.4 * (u * 5.2).sin()).sin();
                    let fleck = (p.z * 18771. + p.y * 8913.).sin();
                    let edge = (2. * t - 1.).powi(14);
                    let light = 0.93 + 0.074 * score + 0.027 * fleck - 0.28 * edge;
                    let normal =
                        vec3(-1., side * edge * (t - 0.5) * 0.35, score * 0.064).normalize();
                    dst.vertex(p, normal, tint(darken(cut, light)));
                }
                if start > first {
                    for i in 0..stride - 1 {
                        let a = start - stride + i;
                        let b = start + i;
                        if side < 0. {
                            dst.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
                        } else {
                            dst.indices.extend([a, b + 1, a + 1, a, b, b + 1]);
                        }
                    }
                }
            };
            row(rows[0].0, rows[0].1, rows[0].2);
            for pair in rows.windows(2) {
                let (z, a, b) = pair[0];
                let (end, c, d) = pair[1];
                let count = ((end - z) / 0.000135).ceil().max(1.) as usize;
                for j in 1..=count {
                    let t = j as f32 / count as f32;
                    row(z + t * (end - z), a + t * (c - a), b + t * (d - b));
                }
            }
        }
    }
}

/// Mated profile, shared with the inspection spring solver. Heights
/// increase into the plug. Radii are relative to each hole's nominal size.
pub(crate) const SPRING_ROWS: &[(f32, f32, f32)] = &[
    (0.00280, 0.975, 1.006),
    (0.00291, 0.963, 1.025),
    (0.00316, 0.939, 1.043),
    (0.00360, 0.923, 1.050),
    (0.00460, 0.887, 1.021),
    (0.00585, 0.863, 0.991),
    (0.00795, 0.843, 0.971),
    (0.00950, 0.837, 0.965),
    (0.01050, 0.842, 0.970),
    (0.01185, 0.875, 0.996),
    (0.01345, 0.909, 1.032),
    (0.01490, 0.935, 1.046),
    (0.01660, 0.942, 1.058),
];

// Pressure polishes the nickel in a narrow track. With use, brass shows
// through the plating in irregular patches; dark oxide collects at splits.
fn spring(s: Revolve, dst: &mut Batch, wear: usize) {
    let grade = wear as f32 / 4.;
    let nickel = tint(0xd5d5c9);
    let brass = tint(0xcb894c);
    let oxide = tint(0x75412c);
    let finish = |z: f32, angle: f32, inside: bool| {
        let k = z * 1000.;
        let pressure = (1. - (k - 9.5).abs() / 3.1).max(0.);
        let streak = (angle * 38.1 + (k * 1.3).sin() * 0.82).sin();
        let rub =
            ((angle * 4.1).cos() * 0.28 + (angle * 12.4 + k * 1.52).sin() * 0.14 + streak * 0.06)
                .abs();
        let amount = (grade * (1.25 + rub) - 0.15 - pressure * 0.42).clamp(0., 1.);
        let edge = ((s.to - angle).min(angle - s.from) * 18.).clamp(0., 1.);
        let stain = grade * (0.12 + 0.49 * (1. - edge) + 0.67 * rub);
        let base = nickel.mix(&brass, amount).mix(&oxide, stain.min(1.));
        let brightness = if inside {
            0.87 + 0.19 * pressure + 0.09 * streak + 0.17 * (1. - (k - 3.15).abs() / 0.48).max(0.)
        } else {
            0.68 + 0.08 * streak
        };
        LinearRgba::rgb(
            base.red * brightness,
            base.green * brightness,
            base.blue * brightness,
        )
    };
    s.finish(
        dst,
        SPRING_ROWS,
        [0xa69063, 0xc69c63, 0xac7644, 0x9a6638, 0x865131][wear],
        finish,
    );
}

fn assembly(
    rubber: &mut Batch,
    metal: &mut Batch,
    s: Revolve,
    index: usize,
    grade: usize,
    active: bool,
) {
    let seat = [0x202328, 0x2b2927, 0x38332f, 0x43372e, 0x523625][grade];
    let rim = [0x595f63, 0x686560, 0x7d6651, 0x936840, 0xa06133][grade];
    s.solid(
        rubber,
        &[
            (0., 1.221, 1.249),
            (0.00008, 1.194, 1.279),
            (0.00028, 1.155, 1.325),
            (0.00068, 1.124, 1.355),
            (0.00129, 1.098, 1.373),
            (0.00254, 1.090, 1.383),
            (0.00315, 1.090, 1.391),
            (0.00346, 1.090, 1.299),
            (0.0156, 1.090, 1.299),
            (0.0168, 1.090, 1.332),
        ],
        seat,
        0x57554e,
    );
    s.solid(
        rubber,
        &[
            (-0.000025, 1.218, 1.25),
            (0.000012, 1.187, 1.283),
            (0.000239, 1.156, 1.323),
        ],
        rim,
        0x9b815d,
    );
    if !active {
        // Empty AC clearance wells on CCS1 have a blind dielectric floor,
        // with no bus, ferrule or metal behind them.
        s.solid(
            rubber,
            &[(WELL_DEPTH, 0., 1.345), (0.0177, 0., 1.345)],
            0x090b0e,
            0x5e5654,
        );
        return;
    }
    let count = if s.radius > 0.006 {
        8
    } else if s.radius > 0.003 {
        6
    } else {
        4
    };
    let arc = TAU / count as f32;
    let gap = 0.024 + grade as f32 * 0.004;
    let half = s.to < PI;
    for i in 0..if half { count / 2 } else { count } {
        let base = arc * i as f32 - FRAC_PI_2;
        let steps = if s.steps < 48 { 5 } else { 120 / count };
        spring(
            Revolve {
                from: base + gap,
                to: base + arc - gap,
                steps,
                ..s
            },
            metal,
            grade,
        );
    }
    // A rolled copper bus ties the leaves to their own rear ferrule.
    s.solid(
        metal,
        &[
            (0.0148, 1.035, 1.061),
            (0.0151, 1.026, 1.082),
            (0.0156, 1.020, 1.082),
            (0.0167, 0.921, 1.081),
        ],
        0xac7547,
        0xf5c884,
    );
    // Concave dark floor behind the pin. The exposed copper cross-section
    // shows the conductive path through to the crimp in the inspection view.
    s.finish(
        metal,
        &[
            (0.01660, 0.919, 1.078),
            (0.01673, 0.864, 1.078),
            (0.01680, 0.570, 1.026),
            (0.01693, 0.525, 1.026),
            (0.01695, 0.0, 1.026),
            (0.01770, 0.0, 1.026),
        ],
        0xd5915d,
        |z, _, _| tint(if z < 0.01678 { 0x66402e } else { 0x292123 }),
    );
    s.solid(
        rubber,
        &[(0.0168, 1.026, 1.332), (0.0177, 1.026, 1.332)],
        0x242528,
        0x57554e,
    );
    for j in 0..grade * 7 {
        let n = j as f32 + index as f32 * 7.75;
        let dir = ray(n * 2.3894 + 0.47 * (n * 2.117).cos());
        if half && dir.x < 0.24 {
            continue;
        }
        let p = s.origin + (dir * s.radius * 1.236).extend(-0.000047);
        mark(
            rubber,
            p,
            (dir.perp() * (0.045 + 0.21 * n.cos().abs()) + dir * (n.sin() * 0.071)).extend(0.)
                * s.radius,
            FRONT,
            0.000086 + grade as f32 * 0.000027,
            if j.is_multiple_of(3) {
                0x261510
            } else {
                0xc39468
            },
        );
    }
}

/// Show the stripped end of this lead inside the swaged barrel. The saw
/// passes along the axis of one row in a hex-packed bundle, so the next
/// row is visible through the narrow gaps between split copper strands.
fn conductor(s: Revolve, metal: &mut Batch) {
    let n = if s.radius > 0.006 {
        5
    } else if s.radius > 0.003 {
        3
    } else {
        2
    };
    let strand = 0.644 / (2 * n + 1) as f32;
    for col in 0..=n + 1 {
        for row in -n..=n {
            let x = col as f32 * 3_f32.sqrt();
            let y = (2 * row + (col % 2)) as f32;
            if x.hypot(y) > (2 * n) as f32 + 0.02 {
                continue;
            }
            let origin = vec3(x, y, 0.) * (strand * s.radius);
            let wire = Revolve {
                origin,
                radius: strand * s.radius,
                from: -FRAC_PI_2,
                to: if col == 0 { FRAC_PI_2 } else { 3. * FRAC_PI_2 },
                steps: if col == 0 { 8 } else { 16 },
            };
            let tint = 0.92 + 0.12 * (x * 8.71 + y * 2.15).sin();
            wire.solid(
                metal,
                &[
                    (0.01832, 0., 0.989),
                    (0.02536, 0., 0.989),
                    (0.02546, 0., 0.887),
                ],
                darken(0xb86d41, tint),
                darken(0xe78954, tint),
            );
        }
    }
}

pub(super) fn section(index: usize, grade: u8, active: bool) -> Vec<Mesh> {
    let [mut rubber, mut shell, mut metal] = std::array::from_fn(|_| Batch::default());
    let s = Revolve {
        origin: Vec3::ZERO,
        radius: PINS[index].2,
        from: -FRAC_PI_2,
        to: FRAC_PI_2,
        steps: 64,
    };
    assembly(
        &mut rubber,
        &mut metal,
        s,
        index,
        grade.min(4) as usize,
        active,
    );
    // Stepped polymer carrier with two undercuts. The front groove holds
    // a sealing ring and the rear one captures a retaining spring.
    let color = if index >= 5 { 0x3b4147 } else { 0x494e52 };
    s.solid(
        &mut shell,
        &[
            (FACE, 1.387, 1.500),
            (0.0031, 1.390, 1.550),
            (0.0036, 1.304, 1.577),
            (0.0049, 1.304, 1.577),
            (0.0051, 1.304, 1.546),
            (0.0052, 1.304, 1.422),
            (0.0067, 1.304, 1.422),
            (0.0068, 1.304, 1.556),
            (0.0070, 1.304, 1.577),
            (0.0083, 1.304, 1.577),
            (0.0086, 1.304, 1.511),
            (0.0118, 1.304, 1.511),
            (0.0119, 1.304, 1.570),
            (0.0129, 1.304, 1.570),
            (0.0131, 1.304, 1.391),
            (0.0145, 1.304, 1.391),
            (0.0146, 1.304, 1.565),
            (0.0155, 1.304, 1.565),
            (0.0157, 1.335, 1.552),
            (0.0168, 1.335, 1.487),
            (0.0177, 1.335, 1.436),
        ],
        color,
        0xb4afa1,
    );
    s.solid(
        &mut rubber,
        &[
            (0.00522, 1.488, 1.509),
            (0.00538, 1.439, 1.565),
            (0.00557, 1.423, 1.575),
            (0.00637, 1.423, 1.575),
            (0.00655, 1.436, 1.563),
            (0.00668, 1.488, 1.509),
        ],
        0x20252a,
        0x353438,
    );
    if !active {
        // No spring clip, conductor or crimp behind a clearance hole.
        return vec![rubber.finish(), shell.finish()];
    }
    s.solid(
        &mut metal,
        &[
            (0.01312, 1.422, 1.522),
            (0.01324, 1.393, 1.574),
            (0.01421, 1.393, 1.574),
            (0.01442, 1.422, 1.522),
        ],
        0x99a1a7,
        0x9298a1,
    );
    s.solid(
        &mut rubber,
        &[
            (0.01770, 1.026, 1.397),
            (0.01792, 1.051, 1.453),
            (0.01833, 1.051, 1.453),
            (0.01842, 1.051, 1.275),
            (0.01912, 0.962, 1.275),
            (0.01930, 0.961, 1.050),
        ],
        0x24232a,
        0x564d49,
    );
    // A shoulder seats against the dielectric. The two die impressions
    // compress the ferrule around the end of the conductor.
    s.solid(
        &mut metal,
        &[
            (0.01770, 0., 1.026),
            (0.01792, 0., 1.051),
            (0.01832, 0., 1.051),
            (0.01833, 0.645, 1.051),
            (0.01842, 0.645, 1.051),
            (0.01912, 0.645, 0.962),
            (0.01942, 0.645, 0.961),
            (0.01966, 0.645, 0.841),
            (0.02015, 0.645, 0.841),
            (0.02038, 0.645, 0.948),
            (0.02092, 0.645, 0.948),
            (0.02112, 0.645, 0.841),
            (0.02156, 0.645, 0.841),
            (0.02184, 0.645, 0.948),
            (0.02228, 0.645, 0.948),
            (0.02244, 0.647, 0.913),
        ],
        0xb88d57,
        0xdea669,
    );
    conductor(s, &mut metal);
    s.solid(
        &mut rubber,
        &[
            (0.02274, 0.647, 0.793),
            (0.02296, 0.647, 0.893),
            (0.02341, 0.647, 0.930),
            (0.02526, 0.647, 0.930),
            (0.02546, 0.647, 0.894),
        ],
        0x282c34,
        0x49484b,
    );
    vec![rubber.finish(), shell.finish(), metal.finish()]
}

pub(super) fn build(rubber: &mut Batch, metal: &mut Batch, model: usize, wear: [u8; 7], shell: u8) {
    plate(rubber, false, shell.min(4) as usize, model);
    let standard = plug_standard(model);
    if standard == ConnectorStandard::Ccs1 {
        plate(rubber, true, shell.min(4) as usize, model);
    }
    for (i, (x, y, r)) in pins(model)
        .iter()
        .copied()
        .enumerate()
        .take(standard.positions())
    {
        let s = Revolve {
            origin: vec3(x, y, 0.),
            radius: r,
            from: -FRAC_PI_2,
            to: 3. * FRAC_PI_2,
            steps: if rubber.macro_lens { 96 } else { 24 },
        };
        assembly(
            rubber,
            metal,
            s,
            i,
            wear[i].min(4) as usize,
            used_pins(model).contains(&i),
        );
    }
}
// A thin directional witness mark left by the holster or by repeated
// mating. The strip lies on the same polygonal section as the shell.
// Tapered ends and tilted normals make the polished edges catch the light.
struct Surface {
    origin: Vec3,
    radius: f32,
    sides: u32,
    clock: Vec2,
    start: f32,
    end: f32,
}

impl Surface {
    fn score(&self, dst: &mut Batch, index: u32, color: u32, strength: f32) {
        let n = index as f32;
        let group = (index / 4) as f32;
        let amplitude = 0.095 * (group * 1.33).sin() + 0.026 * (n * 4.33).cos();
        let begin = (0.5 + 0.5 * (group * 2.93).cos()) * 0.54 + 0.18 * (n * 3.33).cos().abs();
        let length = (0.085 + 0.53 * (n * 1.49).sin().powi(2)).min(0.995 - begin);
        let angle = group * 2.399966 + 0.083 * (n * 3.7).cos();
        let u = self.clock;
        let v = u.perp();
        let ring = |rad: f32| {
            let p = rad * self.sides as f32 / TAU;
            let at = |i: f32| {
                let pair = ray(i * TAU / self.sides as f32);
                u * pair.x + v * pair.y
            };
            at(p.floor()).lerp(at(p.floor() + 1.), p - p.floor())
        };
        let width = (0.000067 + 0.000198 * (n * 1.73).sin().abs()) * strength;
        for i in 0..=5 {
            let f = i as f32 / 5.;
            let t = begin + f * length;
            let axis = ring(angle + f * amplitude + 0.003 * (n * f).sin());
            let z = self.start + (self.end - self.start) * t;
            let p = (axis * (self.radius + 0.000127)).extend(z) + self.origin;
            for sign in [-1., 1.] {
                let point =
                    p + (axis.perp() * width * sign * (4. * f * (1. - f) + 0.05)).extend(0.);
                let normal = (axis + axis.perp() * sign * 0.31).extend(0.).normalize();
                dst.vertex(
                    point,
                    normal,
                    tint(darken(color, if sign > 0. { 0.66 } else { 1.12 })),
                );
            }
            if i > 0 {
                let a = dst.offset() - 4;
                dst.indices.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
            }
        }
    }
}

pub(super) fn weather(model: usize, shell: &mut Batch, rubber: &mut Batch, condition: u8) {
    let grade = condition.min(4) as u32;
    if grade == 0 {
        return;
    }
    let style = design(model);
    let amber = tint(0x8a7451);
    let dirt = vec3(amber.red, amber.green, amber.blue);
    let strength = grade as f32 * 0.25;
    // The front of the housing picks up most of the grime. Keep the
    // high points of the handle lighter where gloves rub them clean.
    for (p, c) in shell.positions.iter().zip(&mut shell.colors) {
        let p = Vec3::from_array(*p);
        let age = 0.13
            + 0.33 * (1. - p.z / 0.24).clamp(0., 1.)
            + 0.24 * (p.dot(vec3(131., 183., 492.))).sin().abs()
            + 0.08 * (p.dot(vec3(357., 125., 738.))).cos();
        let faded = Vec3::from_slice(c).lerp(dirt, age * strength);
        c[..3].copy_from_slice(&faded.to_array());
    }
    let spindle = Vec3::Z.any_orthonormal_vector().truncate();
    let barrel = Surface {
        origin: vec3(0., style.brace.y, 0.),
        radius: style.barrel,
        sides: if shell.macro_lens { 96 } else { 20 },
        clock: spindle,
        start: 0.064,
        end: Bend::new(model).start.z - 0.013,
    };
    let seal = Surface {
        origin: Vec3::ZERO,
        radius: 0.045,
        sides: if shell.macro_lens { 96 } else { 20 },
        clock: spindle,
        start: 0.022,
        end: 0.030,
    };
    let nose = Surface {
        origin: Vec3::ZERO,
        radius: 0.033,
        sides: if shell.macro_lens { 128 } else { 48 },
        clock: Vec2::X,
        start: 0.0067,
        end: 0.0188,
    };
    for i in 0..grade * 15 {
        let exposed = if i.is_multiple_of(5) {
            0xd2cbb7
        } else {
            0x675748
        };
        barrel.score(shell, i, exposed, strength + 0.37);
        if i.is_multiple_of(2) {
            let polished = if i.is_multiple_of(6) {
                0x9a9084
            } else {
                0x595149
            };
            seal.score(rubber, i + 17, polished, strength + 0.29);
            nose.score(rubber, i + 5, polished, strength + 0.31);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_centres_are_open_and_only_active_poles_have_springs() {
        for model in (1..=MCS).chain([1, 4].map(|base| plug_model(base, ConnectorStandard::Nacs))) {
            let (mut case, mut springs) = (Batch::default(), Batch::default());
            build(&mut case, &mut springs, model, [4; 7], 4);
            for (i, &(x, y, r)) in pins(model)[..if model == 1 || is_nacs(model) { 5 } else { 7 }]
                .iter()
                .enumerate()
            {
                let center = vec2(x, y);
                let is_live = used_pins(model).contains(&i);
                let present = springs
                    .positions
                    .iter()
                    .any(|p| Vec3::from_array(*p).truncate().distance(center) < r);
                assert_eq!(present, is_live, "model {model}, contact {i}");
                for batch in [&case, &springs] {
                    // Look down each bore. A flat face spanning a hole must
                    // fail, even when its corners are outside the radius.
                    let point = |k: u32| Vec3::from_array(batch.positions[k as usize]);
                    for tri in batch.indices.as_chunks::<3>().0 {
                        let (a, b, c) = (point(tri[0]), point(tri[1]), point(tri[2]));
                        if a.z.min(b.z).min(c.z) > pin_reach(i) {
                            continue;
                        }
                        let [u, v, w] = [a, b, c].map(|p| p.truncate() - center);
                        let edges = vec3(u.perp_dot(v), v.perp_dot(w), w.perp_dot(u));
                        if edges.abs().max_element() < 1e-10 {
                            continue;
                        }
                        assert!(
                            edges.min_element() < 0. && edges.max_element() > 0.,
                            "covered bore, model {model}, contact {i}: {a:?} {b:?} {c:?}"
                        );
                    }
                }
            }
        }
    }
}
