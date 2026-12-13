//! Roadside landscaping and timber stores beyond the QuickCharge parcel.
//! All geometry shares the existing district batches and the same sun/weather.
use super::*;
use std::f32::consts::TAU;

const SPRUCE: [u32; 6] = [0x122f2d, 0x1c3e35, 0x255341, 0x336550, 0x487b66, 0x648973];
const FIR: [u32; 6] = [0x152921, 0x233b2c, 0x315238, 0x426440, 0x5e7e4e, 0x7f945a];
const BIRCH: [u32; 6] = [0x794122, 0x9c5019, 0xb56712, 0xd29021, 0xe9af35, 0xf1cc70];

fn radial(yaw: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    vec3(c, 0., s)
}

// A close spruce has a drooping, two-part bough. Each of the alternating
// side shoots has its own short, upturned tips. No broad cone faces.
fn spruce(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    let shades = if rng.random_bool(0.52) { SPRUCE } else { FIR };
    let phase = rng.random_range(0.0..TAU);
    let leader = (Vec3::Y + radial(phase) * rng.random_range(0.004..0.016)) * h;
    for (a, z, radius, color) in [
        (-0.015, 0.294, 0.0155, 0x635047),
        (0.287, 0.644, 0.0101, 0x544138),
        (0.637, 0.986, 0.0058, 0x493a2d),
    ] {
        b.walls
            .rod(p + leader * a, p + leader * z, h * radius, color);
    }
    let small = h < 4.;
    let spread = (h * rng.random_range(0.21..0.272)).min(1.84) * if small { 1.14 } else { 1. };
    let low = rng.random_range(0.211..0.259);
    let layers = if small { 9 } else { 14 };
    for i in 0..layers {
        let t = i as f32 / layers as f32;
        let branches = if small || t > 0.7 { 6 } else { 8 };
        let forks = if small || t > 0.7 { 3 } else { 5 };
        let turn = phase + i as f32 * 2.39996;
        for j in 0..branches {
            let yaw = turn + (j as f32 + rng.random_range(-0.24..0.24)) * TAU / branches as f32;
            let origin = p + leader * (low + (0.972 - low) * t + rng.random_range(-0.019..0.021));
            let pitch = -0.38 + 0.65 * t * t + rng.random_range(-0.184..0.176);
            let length = spread * (1. - 0.899 * t).powf(0.561) * rng.random_range(0.73..1.09);
            // Lift the skirt over the promenade. Only the low branches
            // facing the public path need trimming.
            let headroom = ((origin.y - p.y - 2.81) * 1.64).clamp(0., 1.);
            let skirt = if small { 0.76 } else { 0.84 };
            let limit = (skirt + headroom) / (0.6 + 0.4 * yaw.sin().abs());
            let length = length.min(limit);
            let bend = yaw + rng.random_range(-0.171..0.18);
            let rise = pitch + rng.random_range(0.23..0.53);
            let dir = |a: f32, v: f32| radial(a) * v.cos() + Vec3::Y * v.sin();
            let joint = origin + dir(yaw, pitch) * (0.53 * length);
            let end = joint + dir(bend, rise) * (0.47 * length);
            let tint = (t * 2.66) as usize + rng.random_range(0..2);
            // Short, overlapping sprays in the shade of the leader keep
            // the trunk from showing through a young tree at a distance.
            let fullness = if small { 1.39 } else { 1. + t * 0.29 };
            for side in [-1., 1.] {
                let angle = yaw + side * 0.394;
                let tilt = pitch - 0.413 + angle.cos() * 0.181;
                let droop = length * (0.493 + 0.087 * angle.sin());
                b.foliage.blade(
                    origin.lerp(joint, 0.23),
                    angle,
                    tilt,
                    droop,
                    droop * 0.174 * fullness,
                    shades[tint],
                );
            }
            if !small && i < 3 {
                b.walls.rod(origin, joint, h * 0.0022, 0x4a3b2b);
            }
            for (start, angle, tilt, size) in
                [(origin, yaw, pitch, 0.55), (joint, bend, rise, 0.49)]
            {
                b.foliage.blade(
                    start,
                    angle,
                    tilt,
                    length * size,
                    length * 0.08 * fullness,
                    shades[tint],
                );
            }
            for k in 0..forks {
                for side in [-1., 1.] {
                    let r = (k as f32 + rng.random_range(0.28..0.77)) / forks as f32;
                    let u = 0.064 + 0.797 * r;
                    let base = if u < 0.53 {
                        origin.lerp(joint, u / 0.53)
                    } else {
                        joint.lerp(end, (u - 0.53) / 0.47)
                    };
                    let angle = yaw + side * (1.18 - u * 0.67 + rng.random_range(-0.18..0.21));
                    let tilt = pitch - 0.36 + u * 0.74 + rng.random_range(-0.32..0.234);
                    let size = length * (0.477 - u * 0.32) * rng.random_range(0.81..1.13);
                    let sweep = dir(angle, tilt) * size;
                    b.foliage.blade(
                        base,
                        angle,
                        tilt,
                        size,
                        size * 0.155 * fullness,
                        shades[tint],
                    );
                    for m in 0..if small { 2 } else { 3 } {
                        let curl = if m == 1 { -side } else { side };
                        let offset = 0.237 + m as f32 * 0.269;
                        let thread = size * rng.random_range(0.412..0.689);
                        let hue = (tint + rng.random_range(0..=1) + usize::from(m == 2)).min(5);
                        b.foliage.blade(
                            base + sweep * offset,
                            angle + curl * rng.random_range(0.43..0.959),
                            tilt + rng.random_range(-0.43..0.61) + 0.21 * offset,
                            thread,
                            thread * rng.random_range(0.111..0.19) * fullness,
                            shades[hue],
                        );
                    }
                }
            }
            for side in [-1., 1.] {
                b.foliage.blade(
                    joint.lerp(end, 0.79),
                    bend + side * 0.31,
                    rise + 0.23,
                    length * 0.231,
                    length * 0.023,
                    shades[tint + 1],
                );
            }
        }
    }
    for i in 0..19 {
        let size = h * rng.random_range(0.036..0.069);
        b.foliage.blade(
            p + leader * (0.937 + 0.002 * i as f32),
            i as f32 * 2.4,
            rng.random_range(0.76..1.42),
            size,
            size * 0.144,
            shades[3 + i % 3],
        );
    }
}

fn birch(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    let phase = rng.random_range(0.0..TAU);
    let fork = p + Vec3::Y * h * 0.26;
    b.walls.rod(p, fork, h * 0.017, 0xb6ab95);
    for i in 0..3 {
        let a = phase + i as f32 * 2.12;
        let top = fork + (radial(a) * 0.138 + Vec3::Y * (0.69 - 0.077 * i as f32)) * h;
        let length = top - fork;
        b.walls.rod(fork, top, h * 0.0072, 0xd8cebc);
        for k in 0..6 {
            let knot = fork + length * (0.084 + k as f32 * 0.157);
            b.walls
                .rod(knot, knot + length * 0.012, h * 0.0077, 0x574b41);
            let dir = a + k as f32 * 2.4;
            let tip = knot + (radial(dir) * rng.random_range(0.084..0.197) + Vec3::Y * 0.135) * h;
            b.walls.rod(knot, tip, h * 0.004, 0x79634d);
            for j in 0..3 {
                let v = dir + j as f32 * 2.31;
                let q = knot.lerp(tip, 0.38 + j as f32 * 0.305);
                let twig = q + (radial(v) * 0.052 + Vec3::Y * 0.071) * h;
                b.walls.rod(q, twig, h * 0.0022, 0x655343);
                if rng.random_bool(0.08) {
                    continue;
                }
                let flush = rng.random_range(1..4);
                // Leaves alternate on hanging branchlets. Keep each stem
                // visible between paired leaves instead of floating a mass
                // of yellow diamonds around the ends of the branches.
                for n in 0..if h < 4. { 4 } else { 7 } {
                    let yaw = v + n as f32 * 2.4 + rng.random_range(-0.33..0.33);
                    let fall = rng.random_range(-0.96..0.51);
                    let length = h * rng.random_range(0.042..0.105);
                    let stem = (radial(yaw) * f32::cos(fall) + Vec3::Y * f32::sin(fall)) * length;
                    b.foliage.blade(twig, yaw, fall, length, 0.008, 0x795430);
                    for leaf in 0..9 {
                        let side = if leaf % 2 == 0 { -1. } else { 1. };
                        let pos = twig + stem * (0.09 + leaf as f32 * 0.112);
                        let pitch = fall * 0.32 + rng.random_range(-1.02..0.87);
                        let size = (h * rng.random_range(0.019..0.049)).min(0.271);
                        b.foliage.blade(
                            pos,
                            yaw + side * rng.random_range(0.38..1.29),
                            pitch,
                            size,
                            size * rng.random_range(0.274..0.413),
                            BIRCH[flush + rng.random_range(0..3)],
                        );
                    }
                }
            }
        }
    }
}

// The convenience store and both charging bays are toward the south edge.
// Limit foreground beds to low junipers and occasional young conifers.
pub(super) fn bed(
    b: &mut Block,
    trees: &mut super::Trees,
    rng: &mut StdRng,
    p: Vec3,
    along: Vec3,
    height: f32,
) {
    let south = along == Vec3::X && p.z > 0.;
    let slot = ((p.dot(along) / 8.).round() as i32 + i32::from(p.x < 0. && along == Vec3::Z))
        .rem_euclid(5);
    if south {
        if slot == 2 || slot == 0 {
            let h = (height * 0.58).min(2.61);
            spruce(trees.at(p, h), rng, p, h);
        }
    } else if slot == 1 && along == Vec3::Z {
        let h = height * 0.784;
        tree(trees.at(p, h), rng, p, h, FALL[0]);
    } else if slot == 3 || slot == 1 {
        birch(trees.at(p, height * 0.806), rng, p, height * 0.806);
    } else {
        spruce(trees.at(p, height * 0.947), rng, p, height * 0.947);
    }
    // Blue-green ground cover, tufts of dried grass and a few spent leaves.
    for j in -4..=4 {
        let at =
            p + along * (j as f32 * 0.368) + along.cross(Vec3::Y) * rng.random_range(-0.33..0.33);
        let tall = j % 3 == 0;
        for n in 0..46 {
            let a = n as f32 * 2.4;
            let size = rng.random_range(0.194..0.47);
            let pitch = rng.random_range(0.4..1.51);
            let (radius, width, tint) = if tall {
                (0.113, 0.009, 0xb79960)
            } else {
                (0.129, 0.036, SPRUCE[rng.random_range(1..6)])
            };
            b.foliage
                .blade(at + radial(a) * radius, a, pitch, size, width, tint);
        }
        b.foliage.maple(
            at + along.cross(Vec3::Y) * 1.16 - Vec3::Y * 0.20,
            j as f32 * 2.4,
            0.156,
            BIRCH[rng.random_range(1..5)],
        );
    }
}

// The forest across the river keeps the original four blades per bough.
pub(super) fn distant(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    let shades = if rng.random_bool(0.52) { SPRUCE } else { FIR };
    let phase = rng.random_range(0.0..TAU);
    let leader = (Vec3::Y + radial(phase) * rng.random_range(0.006..0.033)) * h;
    let spread = (h * rng.random_range(0.214..0.287)).min(3.74);
    let low = rng.random_range(0.18..0.251);
    b.walls
        .rod(p - Vec3::Y * 0.038, p + leader * 0.73, h * 0.014, 0x514130);
    b.walls
        .rod(p + leader * 0.64, p + leader * 0.968, h * 0.007, 0x493d30);
    for i in 0..8 {
        let t = i as f32 / 8.;
        for j in 0..7 {
            let a =
                phase + i as f32 * 2.39996 + (j as f32 + rng.random_range(-0.19..0.19)) * TAU / 7.;
            let start = p + leader * (low + (0.968 - low) * t + rng.random_range(-0.031..0.027));
            let len = spread * (1. - 0.93 * t).powf(0.664) * rng.random_range(0.76..1.12);
            let pitch = -0.34 + 0.51 * t * t + rng.random_range(-0.21..0.148);
            let tint = (t * 2.66) as usize + rng.random_range(0..2);
            b.foliage
                .blade(start, a, pitch, len, 0.32 * len, shades[tint]);
            let edge = radial(a) * pitch.cos() + Vec3::Y * pitch.sin();
            let inner = len * 0.826;
            b.foliage.blade(
                start + Vec3::Y * inner * 0.52,
                a + 0.14,
                -0.94,
                inner * 1.337,
                inner * 0.496,
                shades[tint],
            );
            let q = start + edge * len * 0.34;
            for side in [-1., 1.] {
                let size = len * (0.586 - 0.286 * 0.34) * rng.random_range(0.85..1.29);
                b.foliage.blade(
                    q,
                    a + side * (0.94 - 0.53 * 0.34),
                    pitch + 0.34 * 0.47 + rng.random_range(-0.38..0.16),
                    size,
                    size * 0.382,
                    shades[tint + rng.random_range(0..3)],
                );
            }
        }
    }
    for i in 0..9 {
        b.foliage.blade(
            p + leader * 0.946,
            i as f32 * 2.4,
            1.01,
            h * 0.068,
            h * 0.009,
            shades[3 + i % 3],
        );
    }
}

// Feathery lower branches and a broad copper crown break up the conifer
// line in the middle distance without drawing a full street tree.
pub(super) fn copse(b: &mut Block, rng: &mut StdRng, p: Vec3, h: f32) {
    let palette = if rng.random_bool(0.5) { FALL[0] } else { BIRCH };
    let fork = p + Vec3::Y * h * 0.268;
    b.walls.rod(p, fork, h * 0.021, 0x584534);
    let phase = rng.random_range(0.0..TAU);
    for i in 0..10 {
        let a = phase + i as f32 * 2.399;
        let dir = radial(a);
        let t = i as f32 * 0.1;
        let tip = fork + (dir * (0.261 - t * t * 0.255) + Vec3::Y * (0.131 + t * 0.573)) * h;
        b.walls.rod(fork, tip, h * 0.0083, 0x5c4930);
        for j in 0..4 {
            let yaw = a + j as f32 * 2.4;
            let q = tip + (radial(yaw) * 0.083 + Vec3::Y * rng.random_range(-0.076..0.063)) * h;
            let bias = (t * 2.55) as usize + rng.random_range(0..2);
            for k in 0..11 {
                let len = h * rng.random_range(0.051..0.153);
                b.foliage.blade(
                    q,
                    yaw + 2.4 * k as f32,
                    rng.random_range(-1.18..1.43),
                    len,
                    len * 0.477,
                    palette[bias + rng.random_range(0..3)],
                );
            }
        }
    }
}

// The textured verge starts 19.5 m outside the parcel boundary. The west
// shopfront meets the pavement, the east side gets two planted islands.
pub(super) fn verge(b: &mut Block, rng: &mut StdRng, w: f32, d: f32, road: f32, side: f32) {
    retail::cross_street(b, w, d, road, side);
    let x = |off: f32| side * (w + off);
    let center = (road + d + 8.) * 0.5;
    let granite = [0x897e71, 0x7d8182, 0x6b7170, 0x93918a];
    let west = side < 0.;
    for direction in [-1., 1.] {
        for i in 0..if west { 2 } else { 8 } {
            let k = i as f32;
            let at = center
                + direction
                    * (if west {
                        5.43 + k * 10.2
                    } else {
                        2.897 + k * 2.159
                    });
            let z = if west { 2.672 } else { 2.149 };
            let h = if west { 0.37 } else { 0.264 };
            let u = if west { 20.751 } else { 21.526 };
            let width = if west { 1.183 } else { 3.493 };
            b.stone
                .block([x(u), h * 0.5, at], [width, h, z], granite[i % 4]);
            b.walls.block(
                [x(u), h + 0.017, at],
                [width - 0.179, 0.063, z - 0.057],
                0x493326,
            );
            let p = vec3(x(u), h + 0.039, at);
            if west {
                shrubs(b, rng, p - Vec3::Z * 0.712, 0.384, 0.562);
                shrubs(b, rng, p + Vec3::Z * 0.703, 0.376, 0.491);
            } else {
                if i % 3 == 1 {
                    let height = rng.random_range(2.875..3.351);
                    if i == 4 {
                        birch(b, rng, p, height);
                    } else {
                        spruce(b, rng, p, height);
                    }
                }
                for j in -1..=1 {
                    let q = p + vec3(j as f32 * 0.907, 0., rng.random_range(-0.533..0.498));
                    for n in 0..39 {
                        let yaw = 2.4 * n as f32;
                        let r = rng.random_range(0.139..0.416);
                        let col = if i % 3 == 1 { FIR } else { FALL[2] };
                        b.foliage.blade(
                            q + radial(yaw) * r,
                            yaw,
                            rng.random_range(0.32..1.45),
                            rng.random_range(0.237..0.654),
                            0.117,
                            col[rng.random_range(1..5)],
                        );
                    }
                }
            }
        }
    }
    // Set tall trees back from the road so the 0.18 radian camera can
    // still look over them to the outermost selectable charging bays.
    for i in 0..42 {
        let dx = rng.random_range(52.8..77.2);
        let z = rng.random_range((road + 7.6)..(d + 0.4));
        let p = vec3(x(dx), 0.016, z);
        let h = rng.random_range(5.8..9.2) + 0.126 * (dx - 54.);
        if i % 7 == 1 {
            copse(b, rng, p, h * 0.882);
        } else {
            distant(b, rng, p, h);
        }
    }
    // The north verge is only four metres wide. Keep its paving flush
    // with the riverside promenade and clear of both bridge approaches.
    let bank = -d - 4.;
    let count = ((road - 4. - bank) * 0.5).floor() as i32;
    if count > 0 {
        let mut u = 20.037;
        while u < 69. {
            let v = vec3(x(u), 0.029, bank + count as f32);
            if u < 50. {
                shrubs(b, rng, v, 0.675, 0.661);
            } else {
                let h = rng.random_range(4.1..7.6);
                distant(b, rng, v, h);
            }
            u += rng.random_range(2.92..4.04);
        }
    }
}

// Narrow Main Street shops. The timber upper storey sits over the same
// occupied retail windows, with a steep standing-seam roof and masonry flue.
pub(super) fn shop(b: &mut Block, x: f32, face: f32, w: f32, style: usize) {
    let paint = [0x5e7883, 0x88948a, 0xad6245, 0xbda67f, 0x607673][style % 5];
    let trim = [0x183f3e, 0x423533, 0x304668][style % 3];
    let slate = [0x414a51, 0x3f5455, 0x394552, 0x534c48][style % 4];
    let depth = 9.74 + (style % 3) as f32 * 0.71;
    let z = face - depth * 0.5;
    let eave = 6.72 + (style % 2) as f32 * 0.417;
    let rake = 0.442 + (style % 3) as f32 * 0.045;
    let rise = w * 0.5 * rake;
    let peak = eave + rise;
    let casing = 0xe6ddc9;
    b.brick
        .block([x, 1.512, z - 0.856], [w, 3.024, depth - 1.712], 0xdbbea2);
    b.walls
        .block([x, (eave + 3.) * 0.5, z], [w, eave - 3., depth], paint);
    for side in [-1., 1.] {
        let post = x + side * (w * 0.5 - 0.171);
        b.stone
            .block([post, 1.535, face - 0.786], [0.367, 3.07, 1.77], 0xc6b69e);
        b.walls.block(
            [post, eave * 0.5 + 1.5, face + 0.093],
            [0.227, eave - 3., 0.216],
            casing,
        );
        b.fixtures.post(
            x + side * (w * 0.5 - 0.072),
            face - 0.114,
            0.157,
            eave,
            0.061,
            trim,
        );
    }
    shopfront::retail(b, x, face, w, style, trim);
    let step = 0.176;
    for i in 0..((peak - 3.38) / step) as i32 {
        let y = 3.414 + (i as f32 + 0.5) * step;
        let width = w - 2. * (y - eave).max(0.) / rake;
        if width > 0.05 {
            b.walls
                .block([x, y, face + 0.047], [width, step - 0.009, 0.103], paint);
        }
        if y >= eave - 0.084 && width > 0.05 {
            b.walls
                .block([x, y, z], [width, step + 0.004, depth], paint);
        }
    }
    for y in [3.655, eave] {
        b.walls
            .block([x, y, face + 0.119], [w + 0.068, 0.166, 0.253], casing);
    }
    // Deep sill, divided sash, and paired shutters.
    let count = (w / 3.).round() as i32;
    for j in 0..count {
        let u = x + w * ((j as f32 + 0.5) / count as f32 - 0.5);
        let y = eave - 1.607;
        b.walls
            .block([u, y, face + 0.13], [1.336, 2.095, 0.122], casing);
        let panes = if (style + j as usize).is_multiple_of(3) {
            &mut b.windows
        } else {
            &mut b.fixtures
        };
        panes.block([u, y, face + 0.202], [1.135, 1.925, 0.029], 0x3a4b5a);
        b.walls
            .block([u, y, face + 0.23], [0.043, 1.946, 0.06], casing);
        for k in -1..=1 {
            b.walls.block(
                [u, y + 0.479 * k as f32, face + 0.239],
                [1.201, 0.052, 0.054],
                casing,
            );
        }
        for side in [-1., 1.] {
            b.walls.block(
                [u + side * 0.873, y, face + 0.137],
                [0.373, 2.008, 0.071],
                trim,
            );
            for dy in [-0.768, 0.768] {
                b.walls.block(
                    [u + side * 0.873, y + dy, face + 0.184],
                    [0.367, 0.069, 0.043],
                    STEEL,
                );
            }
        }
        b.stone
            .block([u, y - 1.043, face + 0.218], [1.53, 0.133, 0.383], STONE);
    }
    let pitch = rake.atan();
    let run = (w * 0.5 + 0.262) / pitch.cos();
    for side in [-1., 1.] {
        let rot = Quat::from_rotation_z(-side * pitch);
        let mid = vec3(x, peak, z) + rot * Vec3::X * (side * run * 0.5);
        b.fixtures.add(
            Cuboid::default().into(),
            mid,
            vec3(run, 0.162, depth + 0.956),
            rot,
            slate,
        );
        b.walls.add(
            Cuboid::default().into(),
            mid + Vec3::Z * (depth * 0.5 + 0.471),
            vec3(run, 0.235, 0.109),
            rot,
            casing,
        );
        for j in 0..15 {
            let u = mid + Vec3::Y * 0.097 + Vec3::Z * ((j as f32 - 7.) * depth / 14.);
            b.fixtures.add(
                Cuboid::default().into(),
                u,
                vec3(run, 0.048, 0.047),
                rot,
                0x626e71,
            );
        }
        b.fixtures.block(
            [x + side * (w * 0.5 + 0.238), eave - 0.151, z],
            [0.116, 0.152, depth + 0.95],
            0x4c5b5d,
        );
    }
    b.fixtures
        .block([x, peak + 0.076, z], [0.226, 0.123, depth + 0.973], slate);
    let u = x + w * 0.248;
    let flue = peak - rise * 0.5 + 0.883;
    b.brick
        .block([u, flue - 0.37, z - 1.43], [0.751, 2.337, 0.858], 0xd3aca1);
    b.stone
        .block([u, flue + 0.783, z - 1.43], [0.91, 0.17, 0.985], STONE);
    b.fixtures
        .block([u, flue + 0.894, z - 1.43], [0.618, 0.163, 0.631], LAMP);
    // Slatted attic vent under the gable.
    b.walls.block(
        [x, eave + rise * 0.43, face + 0.159],
        [0.924, 0.868, 0.115],
        casing,
    );
    for k in -3..=3 {
        b.fixtures.block(
            [x, eave + rise * 0.43 + k as f32 * 0.099, face + 0.239],
            [0.704, 0.072, 0.082],
            trim,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn street_trees_leave_room_for_walkers_on_both_promenades() {
        // The nearer lane runs 1.4 m from the north planters and 1.3 m
        // from the south planters. Allow for a shoulder and the stride.
        let mut rng = StdRng::seed_from_u64(854);
        for (side, room, heights) in [
            (-1., 1.1, [7.1, 8.2, 9.45, 7.1]),
            (1., 1.0, [5.1, 6.7, 8.2, 6.3]),
        ] {
            for (x, height) in [0., 8., 16., 24.].into_iter().zip(heights) {
                let p = vec3(x, 0.337, side * 28.);
                let mut trees = super::super::Trees::default();
                let mut bed_frame = Block::default();
                bed(&mut bed_frame, &mut trees, &mut rng, p, Vec3::X, height);
                let foliage = trees
                    .0
                    .into_iter()
                    .map(|(_, b)| b.foliage)
                    .chain([bed_frame.foliage]);
                for plant in foliage {
                    let mesh = plant.mesh();
                    let points = mesh
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    for &[_, y, z] in points {
                        // Leaves lying on the pavement at 13 cm are intentional.
                        if (0.18..2.2).contains(&y) {
                            assert!(side * (z - p.z) < room, "intrusion at height {y}, z {z}");
                        }
                    }
                }
            }
        }
    }
}
