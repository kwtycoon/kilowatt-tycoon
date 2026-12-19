//! Geometry shared by the stowed loop, paid-out lead and connector viewer.
//! All dimensions here are unscaled metres in the dispenser's local frame.
use super::*;

/// Midpoint samples of a cubic Hermite curve. The input is in payout order.
/// Keep solver particles as exact even samples through the hanging span.
/// Only the last corner just outside the handle gets a tangent fillet.
/// Scale both adjacent derivatives together at a knot to limit overshoot.
/// Each derivative contributes 1/8 at the midpoint, so its component
/// perpendicular to either chord is bounded by four times the allowance.
pub(crate) fn wire_path(model: usize, line: &[Vec3; NODES]) -> Vec<Vec3> {
    let limit = (0.30 * radius(model)).min(0.006);
    let mut slope = [Vec3::ZERO; NODES];
    slope[0] = line[1] - line[0];
    for (i, row) in line.windows(3).take(NODES - 3).enumerate() {
        let (a, b) = (row[1] - row[0], row[2] - row[1]);
        let (u, v) = (a.length(), b.length());
        // Harmonic-mean spacing never reaches twice the shorter edge,
        // and tends smoothly to zero for two coincident particles.
        let m = (a * v + b * u) / (u + v).max(1e-7);
        let bend = a.cross(b).length() / (u + v).max(1e-7);
        slope[i + 1] = m * (4. * limit / bend.max(4. * limit));
    }
    let mut samples = Vec::with_capacity(2 * NODES + 3);
    for i in 0..NODES - 3 {
        samples.push(line[i]);
        samples.push(line[i].midpoint(line[i + 1]) + (slope[i] - slope[i + 1]) * 0.125);
    }
    // The final solver link is rigidly aligned with the grip. Tangent
    // circles ease the transition into it without a dent on the inside
    // of a steep bend. For turn angle theta, a tangent distance d cuts
    // off d*tan(theta/4) from the corner. Never trim more than 5 mm.
    let [p, q, r] = [line[NODES - 3], line[NODES - 2], line[NODES - 1]];
    let a = (p - q).normalize_or_zero();
    let b = (r - q).normalize_or_zero();
    let cos_half = 0.5 * (a - b).length();
    let sin_half = 0.5 * (a + b).length();
    let run =
        (0.005 * (1. + cos_half) / sin_half.max(1e-6)).min(0.6 * p.distance(q).min(q.distance(r)));
    let start = q + a * run;
    let tangent = slope[NODES - 3] * (1. - run / p.distance(q).max(1e-6));
    samples.push(p);
    samples.push(p.midpoint(start) + (tangent - (start - p)) * 0.125);
    // Rational quadratic, weight cos(theta/2) on the middle control.
    for t in [0., 0.25, 0.5, 0.75, 1.] {
        let u = 1. - t;
        let weight = u * u + 2. * u * t * cos_half + t * t;
        samples.push(q + (a * u * u + b * t * t) * (run / weight));
    }
    samples.extend([(q + b * run).midpoint(r), r]);
    samples
}

#[path = "jacket/surface.rs"]
mod surface;
pub(crate) use surface::jacket_material;
use surface::{METAL, POLYMER};

/// Arc length is measured from the outlet, in metres. Material coordinates
/// count backwards from the connector so texture comes out of the cabinet
/// during payout and stays registered with the handheld end.
#[derive(Clone, Copy)]
struct Frame {
    p: Vec3,
    t: Vec3,
    x: Vec3,
    distance: f32,
}

impl Frame {
    fn y(self) -> Vec3 {
        self.t.cross(self.x)
    }
}

fn frames(path: &[Vec3], side: f32) -> Vec<Frame> {
    let mut frames = Vec::with_capacity(path.len());
    let mut previous = (path[1] - path[0]).normalize_or(Vec3::NEG_Y);
    let reference = Vec3::X * side;
    let mut x = (reference - previous * previous.dot(reference))
        .normalize_or(previous.any_orthonormal_vector());
    let mut distance = 0.;
    for (i, &p) in path.iter().enumerate() {
        let delta = p - path[i.saturating_sub(1)];
        distance += delta.length();
        let before = delta.normalize_or(previous);
        let after = (path[(i + 1).min(path.len() - 1)] - p).normalize_or(before);
        let t = (before + after).normalize_or(after);

        // Minimal rotation between consecutive tangents, without picking a
        // new "up" axis near a horizontal run. A local inflection or a
        // vertical tangent cannot turn a tracer through half a revolution.
        let denom = 1. + previous.dot(t);
        if denom > 1e-5 {
            x -= (previous + t) * (x.dot(t) / denom);
        }
        x = (x - t * x.dot(t)).normalize_or(t.any_orthonormal_vector());
        frames.push(Frame { p, t, x, distance });
        previous = t;
    }
    frames
}

// Interpolate an orthogonal ring frame a known distance along the cable.
// A few millimetres of overlap at either end bury the mating seam inside
// the rigid boot. Sleeves farther along the line follow the real bend.
fn at(frames: &[Frame], s: f32) -> Frame {
    let i = frames.partition_point(|a| a.distance < s);
    if i == 0 || i == frames.len() {
        let mut f = frames[i.min(frames.len() - 1)];
        f.p += f.t * (s - f.distance);
        f.distance = s;
        return f;
    }
    let (a, b) = (frames[i - 1], frames[i]);
    let v = ((s - a.distance) / (b.distance - a.distance).max(1e-7)).clamp(0., 1.);
    let t = a.t.lerp(b.t, v).normalize_or(a.t);
    let r = a.x.lerp(b.x, v);
    let x = (r - t * r.dot(t)).normalize_or(t.any_orthonormal_vector());
    Frame {
        p: a.p.lerp(b.p, v),
        x,
        t,
        distance: s,
    }
}

// High-visibility co-extrusion matched to the grip family. A pale edge
// reads against asphalt, the dark base reads against concrete and paint.
fn tracer(model: usize) -> u32 {
    match model {
        1 => 0x36c6b8,
        2 => 0xf3a631,
        4 => 0xe95337,
        super::MCS => 0xf9a41e,
        _ => 0x5da4db,
    }
}

const RIM: usize = 21;

// Duplicate the seam vertex to keep the weave continuous in the UV
// chart. The copy is never connected back to the same point by a face.
fn open_ring(mesh: &mut Batch, sides: u32) {
    let base = mesh.offset() - 2 * (sides + 1);
    for a in base..base + sides {
        let b = a + sides + 1;
        mesh.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
    }
}

/// Distance through the circular cross section along the wheel's feed axis.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Kerf {
    pub index: usize,
    pub feed: Vec3,
    pub depth: f32,
}

fn sweep(mesh: &mut Batch, model: usize, frames: &[Frame], cut: Option<Kerf>) {
    // Concentrate vertices at the narrow inlaid braid on each third of
    // the profile. Vertex pigment keeps this visible in software rendering.
    const EDGE: [f32; 8] = [0., 0.039, 0.127, 0.155, 0.198, 0.462, 0.731, 1.];
    let tinting = [
        0x192027,
        tracer(model),
        tracer(model),
        0xd8dfdb,
        0x1c2229,
        0x343c44,
        0x272f36,
        0x192027,
    ]
    .map(tint);
    let detail = if mesh.macro_lens { 3 } else { 1 };
    let sides = RIM * detail;
    let mut profile = Vec::with_capacity(sides + 1);
    for index in 0..=sides {
        let lane = index / (7 * detail);
        let j = index / detail % 7;
        let f = (index % detail) as f32 / detail as f32;
        let u = (lane as f32 + EDGE[j] + f * (EDGE[j + 1] - EDGE[j])) / 3.;
        let (sin, cos) = if index == sides {
            (0., 1.)
        } else {
            ops::sin_cos(TAU * u)
        };
        let color = tinting[j] * (1. - f) + tinting[j + 1] * f;
        profile.push((cos, sin, u, color));
    }
    let r = radius(model);
    let length = frames.last().unwrap().distance;
    let mut first = true;
    let mut ring = |frame: Frame, inset: Option<(Kerf, f32)>| {
        let y = frame.y();
        let v = (length - frame.distance) / 0.186;
        for &(cos, sin, u, mut color) in &profile {
            let n = frame.x * cos + y * sin;
            let mut p = frame.p + n * r;
            let mut normal = n;
            let mut uv = [0.002 + 0.496 * u, v];
            if let Some((cut, offset)) = inset {
                let removed = cut.depth - r - n.dot(cut.feed) * r;
                if removed > 0. {
                    // Fold only the swept arc into the slit. The far side
                    // still bridges the two shoulders until actual failure.
                    let inside = offset.abs() <= 0.0026;
                    if inside {
                        p += cut.feed * removed;
                        normal = -cut.feed;
                        color = tint(0x421f13);
                    } else if offset.abs() < 0.006 {
                        normal = -offset.signum() * frame.t;
                        color = tint(0xe39254);
                    } else {
                        color *= 0.38;
                    }
                    uv = POLYMER;
                }
            }
            mesh.vertex(p, normal, color);
            mesh.uvs.push(uv);
        }
        if !first {
            open_ring(mesh, sides as u32);
        }
        first = false;
    };
    for (i, &frame) in frames.iter().enumerate() {
        if let Some(cut) = cut.filter(|k| i == k.index * 2) {
            for offset in [-0.008, -0.0033, -0.0025, 0.0025, 0.0033, 0.008] {
                ring(at(frames, frame.distance + offset), Some((cut, offset)));
            }
        } else {
            ring(frame, None);
        }
    }
}

/// Turn the same profile on a curved mandrel. Slope-aware normals follow
/// the bevel of each moulded rib. Position, excess radius, and finish.
fn sleeve(
    mesh: &mut Batch,
    path: &[Frame],
    origin: f32,
    sign: f32,
    r: f32,
    profile: &[(f32, f32, u32)],
) {
    let count = if mesh.macro_lens { 48 } else { 12 };
    let radial: Vec<_> = (0..count)
        .map(|i| ops::sin_cos(TAU * i as f32 / count as f32))
        .collect();
    for (i, &(offset, extra, shade)) in profile.iter().enumerate() {
        let frame = at(path, origin + sign * offset);
        let a = profile[i.saturating_sub(1)];
        let b = profile[(i + 1).min(profile.len() - 1)];
        let slope = vec2(b.0 - a.0, b.1 - a.1).normalize_or(Vec2::X);
        let color = tint(shade);
        let uv = if matches!(shade, ALLOY | SILVER) {
            METAL
        } else {
            POLYMER
        };
        let y = frame.y() * sign;
        for &(sin, cos) in &radial {
            let n = frame.x * cos + y * sin;
            mesh.vertex(
                frame.p + n * (r + extra),
                n * slope.x - frame.t * (slope.y * sign),
                color,
            );
            mesh.uvs.push(uv);
        }
        if i > 0 {
            mesh.join(count);
        }
    }
}

fn strain_relief(mesh: &mut Batch, model: usize, path: &[Frame], outlet: bool) {
    let start = if outlet {
        0.
    } else {
        path.last().unwrap().distance
    };
    let sign = if outlet { 1. } else { -1. };
    let accent = tracer(model);
    let clamp = if outlet { SILVER } else { accent };
    sleeve(
        mesh,
        path,
        start,
        sign,
        radius(model),
        &[
            (-0.004, -0.0010, BLACK),
            (-0.003, 0.0018, BLACK),
            (0.002, 0.0036, CHARCOAL),
            (0.006, 0.0039, clamp),
            (0.013, 0.0039, clamp),
            (0.015, 0.0023, BLACK),
            (0.019, 0.0020, BLACK),
            (0.021, 0.0036, 0x42454a),
            (0.025, 0.0036, 0x343a41),
            (0.027, 0.0014, BLACK),
            (0.032, 0.0014, BLACK),
            (0.034, 0.0029, 0x41474e),
            (0.038, 0.0029, 0x353c43),
            (0.040, 0.0012, CHARCOAL),
            (0.047, 0.0012, CHARCOAL),
            (0.051, 0.0023, accent),
            (0.059, 0.0023, accent),
            (0.061, 0.0014, 0x41484f),
            (0.063, -0.0008, BLACK),
        ],
    );
}

// A tapered fairlead and moving clevis hold a thin woven suspension line.
// Both terminate in mechanical sleeves, independently of the power cable.
fn tether(mesh: &mut Batch, a: Vec3, b: Vec3, axis: Vec3) {
    let distance = a.distance(b);
    let t = (b - a).normalize_or(Vec3::Y);
    let x = (axis - t * axis.dot(t)).normalize_or(t.any_orthonormal_vector());
    let y = t.cross(x);
    const SIDES: u32 = 8;
    for (p, v) in [(a, 0.), (b, distance / 0.078)] {
        for j in 0..=SIDES {
            let u = j as f32 / SIDES as f32;
            let (s, c) = ops::sin_cos(u * TAU);
            let n = x * c + y * s;
            let color = if j.is_multiple_of(2) {
                0x747d83
            } else {
                0x454c51
            };
            mesh.vertex(p + n * 0.0065, n, tint(color));
            mesh.uvs.push([0.502 + u * 0.246, v]);
        }
    }
    open_ring(mesh, SIDES);
}

fn sling(mesh: &mut Batch, model: usize, reel: Vec3, path: &[Frame], index: usize) {
    let r = radius(model);
    let saddle = path[index];
    let accent = tracer(model);
    sleeve(
        mesh,
        path,
        saddle.distance,
        1.,
        r,
        &[
            (-0.067, -0.001, CHARCOAL),
            (-0.064, 0.004, BLACK),
            (-0.057, 0.006, 0x535762),
            (-0.054, 0.003, CHARCOAL),
            (-0.046, 0.003, CHARCOAL),
            (-0.038, 0.011, 0x393e47),
            (-0.033, 0.013, SILVER),
            (-0.024, 0.013, ALLOY),
            (-0.021, 0.011, CHARCOAL),
            (-0.014, 0.011, 0x34383e),
            (-0.012, 0.011, accent),
            (0.012, 0.011, accent),
            (0.014, 0.011, 0x34383e),
            (0.021, 0.011, CHARCOAL),
            (0.024, 0.013, ALLOY),
            (0.033, 0.013, SILVER),
            (0.038, 0.011, 0x393e47),
            (0.046, 0.003, CHARCOAL),
            (0.054, 0.003, CHARCOAL),
            (0.057, 0.006, 0x535762),
            (0.064, 0.004, BLACK),
            (0.067, -0.001, CHARCOAL),
        ],
    );

    let up = (reel - saddle.p).normalize_or(Vec3::Y);
    let pin = saddle.t.cross(up).normalize_or(saddle.y());
    let normal = pin.cross(saddle.t).normalize_or(saddle.x);
    let swivel = saddle.p + normal * (r + 0.032);
    let pull = (reel - swivel).normalize_or(up);
    tether(mesh, swivel, reel, pin);

    // A metal saddle takes the load. Each end of the pivot has its own
    // circular seat and contrasting rivet head.
    mesh.bore(
        saddle.p,
        normal,
        &[(r + 0.003, 0.017), (r + 0.016, 0.019), (r + 0.031, 0.013)],
        SILVER,
    );
    mesh.turned(
        swivel,
        pin,
        &[
            (-0.023, 0.011),
            (-0.021, 0.018),
            (-0.013, 0.018),
            (-0.010, 0.015),
            (0.010, 0.015),
            (0.013, 0.018),
            (0.021, 0.018),
            (0.023, 0.011),
        ],
        0x586068,
    );
    mesh.turned(
        swivel,
        pin,
        &[
            (-0.026, 0.006),
            (-0.024, 0.008),
            (0.024, 0.008),
            (0.026, 0.006),
        ],
        0xead1a1,
    );
    mesh.bore(
        swivel,
        pull,
        &[
            (0.041, 0.011),
            (0.047, 0.014),
            (0.054, 0.014),
            (0.058, 0.011),
            (0.07, 0.006),
        ],
        ALLOY,
    );
    mesh.uvs.resize(mesh.positions.len(), METAL);
    mesh.bore(
        swivel,
        pull,
        &[
            (0., 0.011),
            (0.021, 0.014),
            (0.027, 0.015),
            (0.033, 0.012),
            (0.052, 0.012),
        ],
        0xf7a129,
    );
    mesh.bore(
        reel,
        -pull,
        &[
            (-0.003, 0.014),
            (0.014, 0.019),
            (0.032, 0.019),
            (0.039, 0.016),
            (0.049, 0.018),
            (0.058, 0.015),
            (0.075, 0.009),
            (0.079, 0.006),
        ],
        0x21272d,
    );
    mesh.uvs.resize(mesh.positions.len(), POLYMER);
    mesh.bore(
        reel,
        -pull,
        &[(0.018, 0.018), (0.020, 0.02), (0.027, 0.02), (0.029, 0.018)],
        SILVER,
    );
    mesh.uvs.resize(mesh.positions.len(), METAL);
}

pub(super) fn build(model: usize, side: f32, line: &[Vec3; NODES], viewer: bool) -> Mesh {
    jacket(model, side, line, viewer, None, anchor(model, side))
}

/// Keep the swivel and saddle on the same path as the ordinary rack,
/// with a site-specific retractor above the dispenser.
#[allow(dead_code, reason = "the offline catalogue only uses the cabinet reel")]
pub(crate) fn suspended_wire(model: usize, side: f32, line: &[Vec3; NODES], reel: Vec3) -> Mesh {
    jacket(model, side, line, false, None, reel)
}

pub(crate) fn scored_wire(model: usize, line: &[Vec3; NODES], kerf: Kerf, reel: Vec3) -> Mesh {
    jacket(model, 1., line, false, Some(kerf), reel)
}

fn jacket(
    model: usize,
    side: f32,
    line: &[Vec3; NODES],
    viewer: bool,
    cut: Option<Kerf>,
    reel: Vec3,
) -> Mesh {
    let path = frames(&wire_path(model, line), side);
    let vertices = if viewer {
        5200
    } else if model == 1 {
        1920
    } else {
        2650
    };
    let mut mesh = Batch {
        macro_lens: viewer,
        positions: Vec::with_capacity(vertices),
        normals: Vec::with_capacity(vertices),
        colors: Vec::with_capacity(vertices),
        uvs: Vec::with_capacity(vertices),
        indices: Vec::with_capacity(6 * vertices),
    };
    sweep(&mut mesh, model, &path, cut);
    strain_relief(&mut mesh, model, &path, false);
    if !viewer {
        strain_relief(&mut mesh, model, &path, true);
        if model != 1 {
            sling(&mut mesh, model, reel, &path, SUPPORT * 2);
        }
    }
    let mut result = mesh.finish();
    if !viewer {
        result.asset_usage = RenderAssetUsages::default();
    }
    result
}

// Retract the jacket along its own arc as the halves part. Keep the
// exposed cores inside the length simulated by the two free ends. This
// also keeps a dropped lead from sprouting wires through the pavement.
fn torn_span(mesh: &mut Batch, model: usize, path: &mut [Frame], fixed: bool, exposed: f32) {
    let r = radius(model);
    let last = *path.last().unwrap();
    let tip = if fixed { last } else { path[0] };
    let peel = (r * 4.6).min(0.092).min(last.distance * 0.35) * exposed;
    let sign = if fixed { 1. } else { -1. };
    let frame = at(path, tip.distance - sign * peel);
    let jacket = if fixed {
        let i = path.partition_point(|f| f.distance < frame.distance);
        path[i] = frame;
        &path[..=i]
    } else {
        let i = path.partition_point(|f| f.distance <= frame.distance) - 1;
        path[i] = frame;
        &path[i..]
    };
    sweep(mesh, model, jacket, None);
    strain_relief(mesh, model, jacket, fixed);
    let p = frame.p;
    let axis = (tip.p - p).normalize_or(frame.t * sign);
    let reach = tip.p.distance(p);
    // A scorched lip and pale filler separate the conductors from the
    // jacket. Fan the two heavy cores, earth and pilots out independently.
    mesh.turned(
        p,
        axis,
        &[
            (-0.68 * r, r * 0.99),
            (-0.32 * r, r * 1.046),
            (-0.08 * r, r * 1.015),
            (0., r * 0.93),
        ],
        0x30231f,
    );
    mesh.turned(
        p,
        axis,
        &[(-0.04 * r, r * 0.87), (0.02 * r, r * 0.81)],
        0xcdad84,
    );
    mesh.uvs.resize(mesh.positions.len(), POLYMER);
    for (i, (x, y, size, color, length)) in [
        (-0.37, 0.16, 0.34, 0xff4223, 1.00),
        (0.37, 0.16, 0.34, 0x239ff8, 0.83),
        (0.00, -0.43, 0.26, 0xffcc27, 0.95),
        (-0.46, -0.35, 0.13, 0xf4e1ca, 0.63),
        (0.46, -0.35, 0.13, 0x23b596, 0.78),
    ]
    .into_iter()
    .enumerate()
    {
        let radial = frame.x * x + frame.y() * y;
        let base = p + radial * r;
        let mut fan = radial * (1.08 * exposed);
        fan.y *= (tip.p.y / (r * 4.)).clamp(0., 1.);
        let out = (axis + fan).normalize_or(axis);
        let bare = r * 0.04 + length * reach;
        let sleeve = bare * 0.62;
        let gauge = r * size;
        mesh.turned(
            base,
            out,
            &[(-0.15 * r, gauge), (sleeve, gauge * 0.97)],
            color,
        );
        mesh.uvs.resize(mesh.positions.len(), POLYMER);
        mesh.turned(
            base,
            out,
            &[(sleeve * 0.74, gauge * 0.76), (bare, gauge * 0.68)],
            0xf98734,
        );
        for j in 0..6 {
            let (s, c) = ops::sin_cos(j as f32 * TAU / 6.);
            let offset = frame.x * c + frame.y() * s;
            let end = bare + exposed * gauge * (0.32 + 0.21 * ((i + j * 3) % 5) as f32);
            mesh.turned(
                base + offset * (0.42 * gauge) + out * (0.85 * bare),
                (out + offset * (0.39 * exposed)).normalize(),
                &[(0., gauge * 0.21), (end - 0.85 * bare, gauge * 0.18)],
                if j % 2 == 0 { 0xffcc82 } else { 0xf0984c },
            );
        }
        mesh.uvs.resize(mesh.positions.len(), METAL);
    }
}

// Keep the material samples (especially the sling) exact. Fair both
// independent spans without ever borrowing a tangent across the break.
fn split_frames(nodes: &[Vec3]) -> Vec<Frame> {
    let mut path = Vec::with_capacity(nodes.len() * 2 - 1);
    for (i, pair) in nodes.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let left = if i == 0 {
            b - a
        } else {
            (b - nodes[i - 1]) * 0.5
        };
        let right = nodes.get(i + 2).map_or(b - a, |p| (*p - a) * 0.5);
        path.extend([
            a,
            a.midpoint(b) + ((left - right) * 0.125).clamp_length_max(0.004),
        ]);
    }
    path.push(*nodes.last().unwrap());
    frames(&path, 1.)
}

#[allow(dead_code, reason = "only built for an incident in the live renderer")]
pub(crate) fn split_wire(
    model: usize,
    fixed: &[Vec3],
    tail: Option<&[Vec3]>,
    eye: Option<Vec3>,
    reel: Vec3,
) -> Mesh {
    let mut mesh = Batch::default();
    let mut stub = split_frames(fixed);
    let r = radius(model);
    let tip = *stub.last().unwrap();
    let exposed = tail.map_or(1., |line| {
        ((tip.p.distance(line[0]) - 0.006) / (6. * r)).clamp(0., 1.)
    });
    torn_span(&mut mesh, model, &mut stub, true, exposed);
    if model != 1
        && let Some(eye) = eye
    {
        let up = (reel - eye).normalize_or(Vec3::Y);
        tether(&mut mesh, eye, reel, Vec3::X);
        mesh.bore(
            eye,
            up,
            &[(0., 0.018), (0.012, 0.027), (0.034, 0.019), (0.051, 0.008)],
            ALLOY,
        );
        mesh.bore(
            reel,
            -up,
            &[(0., 0.015), (0.031, 0.02), (0.076, 0.009)],
            CHARCOAL,
        );
        mesh.uvs.resize(mesh.positions.len(), METAL);
    }
    if let Some(hanging) = tail {
        let mut looped = split_frames(hanging);
        torn_span(&mut mesh, model, &mut looped, false, exposed);
        if model != 1 && eye.is_none() {
            sling(
                &mut mesh,
                model,
                reel,
                &looped,
                (SUPPORT + 1 - fixed.len()) * 2,
            );
        }
    }
    let mut result = mesh.finish();
    result.asset_usage = RenderAssetUsages::default();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn both_cut_ends_show_exposed_cores_after_the_jacket_pulls_back() {
        for model in 1..=MCS {
            for fixed in [true, false] {
                let mut path = split_frames(&[Vec3::ZERO, Vec3::Y * 0.18, Vec3::Y * 0.36]);
                let end = if fixed { 0.36 } else { 0. };
                let mut mesh = Batch::default();
                torn_span(&mut mesh, model, &mut path, fixed, 1.);
                assert_eq!(mesh.positions.len(), mesh.uvs.len());
                // Look along the cable. The metal must extend well past
                // the woven outer layer on both sides of the break.
                let nearest = |metal: bool| {
                    mesh.positions
                        .iter()
                        .zip(&mesh.uvs)
                        .filter(|(_, uv)| if metal { **uv == METAL } else { uv[0] < 0.5 })
                        .map(|(p, _)| (p[1] - end).abs())
                        .reduce(f32::min)
                        .unwrap()
                };
                assert!(nearest(false) - nearest(true) > radius(model) * 2.5);
            }
        }
    }

    #[test]
    fn every_fairing_stays_on_the_clear_side_of_its_overshoot_budget() {
        for model in 1..=5 {
            let mut payout = retracted(model, -1.);
            // Unequal spans, a collapsed span, a corner and a reversal
            // exercise the cases where uniform Catmull-Rom ran outside.
            payout[3] += vec3(0.623, -0.48, 0.17);
            payout[6] = payout[7];
            payout[12] = payout[10];
            for line in [retracted(model, 1.), payout] {
                let path = wire_path(model, &line);
                assert_eq!(path.len(), 2 * NODES + 3);
                assert_eq!(path.last(), line.last());
                for (i, &p) in line.iter().take(NODES - 2).enumerate() {
                    assert_eq!(path[i * 2], p);
                }
                for (i, link) in line.windows(2).take(NODES - 2).enumerate() {
                    let span = link[1] - link[0];
                    let offset = path[i * 2 + 1] - link[0];
                    let along = offset.dot(span) / span.length_squared().max(1e-12);
                    assert!((-1e-4..1.0001).contains(&along));
                    assert!(
                        (offset - span * along).length() < (radius(model) * 0.30).min(0.006) + 1e-6
                    );
                }
            }
        }
    }

    #[test]
    fn last_turn_is_rounded_within_five_mm_and_enters_along_the_grip() {
        let mut line = retracted(4, 1.);
        let q = Vec3::ZERO;
        for angle in [0_f32, 40., 75., 90., 130.] {
            let r = Quat::from_rotation_z(angle.to_radians()) * (Vec3::X * 0.077);
            line[NODES - 4..].copy_from_slice(&[Vec3::NEG_X * 0.24, Vec3::NEG_X * 0.12, q, r]);
            let path = wire_path(4, &line);
            let arc = &path[path.len() - 7..];
            assert!(arc[2].distance(q) <= 0.005001);
            assert!((arc[6] - arc[5]).normalize().dot(r.normalize()) > 0.99999);
            for bend in arc.windows(3) {
                let change = (bend[1] - bend[0]).angle_between(bend[2] - bend[1]);
                assert!(change <= angle.to_radians() * 0.30 + 0.001);
            }
        }
    }

    #[test]
    fn tracers_follow_the_bend_without_rolling_at_a_vertical_or_inflection() {
        for sign in [-1., 1.] {
            let line = std::array::from_fn(|i| {
                let t = i as f32 * TAU / (NODES - 1) as f32;
                vec3(0., t.sin(), -t * 0.5)
            });
            let path = wire_path(3, &line);
            let frames = frames(&path, sign);
            for f in frames {
                assert!(f.t.is_normalized() && f.y().is_normalized());
                assert!(f.x.abs_diff_eq(Vec3::X * sign, 1e-6));
            }
        }
    }

    #[test]
    fn rendered_rings_follow_clearance_samples_with_a_closed_uv_seam() {
        for model in 1..=5 {
            for side in [-1., 1.] {
                let line = retracted(model, side);
                let mesh = wire(model, side, &line);
                let vertices = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let Some(VertexAttributeValues::Float32x2(uv)) =
                    mesh.attribute(Mesh::ATTRIBUTE_UV_0)
                else {
                    panic!("lead is missing its jacket coordinates");
                };
                assert_eq!(vertices.len(), uv.len());
                assert!(uv.iter().flatten().all(|value| value.is_finite()));
                assert!(mesh.indices().unwrap().len() / 3 < 5200);
                for (i, p) in wire_path(model, &line).into_iter().enumerate() {
                    let first = i * (RIM + 1);
                    assert_eq!(vertices[first], vertices[first + RIM]);
                    for &v in &vertices[first..=first + RIM] {
                        assert!((Vec3::from(v).distance(p) - radius(model)).abs() < 1e-6);
                    }
                }
                assert_eq!(uv[(2 * NODES + 2) * (RIM + 1)][1], 0.);
            }
        }
    }
}
