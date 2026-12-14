//! One continuous, flared hull from stem to transom. All curves and
//! stripes follow the same stations, including the lowered boarding gate.
use super::*;

// Leave 20 mm at the nose for the rounded rub rail.
const STEM: f32 = -1.82;
const TRANSOM: f32 = 4.04;
const KEEL: Finish = (3, 0x18252a);
const CAULK: Finish = (3, 0x443327);
const TEAK: [u32; 8] = [
    0xba8556, 0xc39465, 0xb68356, 0xbb8a5c, 0xb78350, 0xcd9860, 0xb88052, 0xc38e5e,
];

fn fade(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn beam(z: f32) -> f32 {
    let fore = ((0.75 - z) / (0.75 - STEM)).clamp(0., 1.);
    let aft = ((z - 1.83) / (TRANSOM - 1.83)).max(0.);
    0.009 + 1.070 * (1. - fore.powf(2.38)).powf(0.92) - 0.092 * aft * aft
}

// The coaming rises smoothly into the windscreen frame. Keep the outer
// skin planar only across the small rebate, fairing back into the hull
// towards the stem, the boarding gate and the lower rub rail.
fn shoulder(z: f32, side: f32) -> f32 {
    if side < 0. {
        return 0.;
    }
    let dz = z - INLET.z;
    fade((dz + 0.668) / 0.506) * fade((0.624 - dz) / 0.488)
}

pub(super) fn sheer(z: f32, s: f32) -> f32 {
    let line = 0.47 + 0.056 * fade((-0.13 - z) / 1.7) - 0.137 * fade((z + 0.39) / 3.65);
    let line = line.lerp(INLET.y + 0.149, shoulder(z, s));
    let gate = if s > 0. {
        fade((z - 0.432) / 0.187) * fade((1.495 - z) / 0.198)
    } else {
        0.
    };
    line + (SILL.y - 0.006 - line) * gate
}

fn rail_y(z: f32) -> f32 {
    0.026 + 0.147 * fade((0.68 - z) / 2.51) + 0.058 * fade((z - 1.44) / 2.6)
}

fn rise(z: f32) -> f32 {
    ((0.24 - z) / (0.24 - STEM)).clamp(0., 1.).powi(3)
}

fn station(t: f32) -> f32 {
    STEM + (TRANSOM - STEM) * t
}

fn keel(z: f32) -> Vec3 {
    vec3(0., WATER - 0.361 + 0.226 * rise(z), z + 0.838 * rise(z))
}

fn chine(z: f32, s: f32) -> Vec3 {
    vec3(
        beam(z) * 0.847 * s,
        WATER + 0.016 + 0.062 * rise(z),
        z + 0.428 * rise(z),
    )
}

fn outer(z: f32, s: f32, t: f32) -> Vec3 {
    let low = chine(z, s);
    let high = vec3(s * beam(z), rail_y(z), z);
    low.lerp(high, t) + Vec3::X * (s * beam(z) * (0.073 * t * (1. - t)))
}

fn crown(z: f32, s: f32, t: f32) -> Vec3 {
    let x = s * beam(z) * (1. - 0.023 * t * t);
    let y = rail_y(z).lerp(sheer(z, s) - 0.031, t);
    let rise = shoulder(z, s) * fade((y - rail_y(z)) / (INLET.y - 0.141 - rail_y(z)));
    // Ease out of the flat mounting land below the surround. An abrupt
    // change of slope here draws a crease in the gelcoat highlight.
    let h = (y - INLET.y).max(-0.168);
    let height = h + 0.024 * (1. - (h + 0.168) / 0.048).max(0.).powi(2);
    let skin = INLET.x + (0.017 - CANT.sin() * height) / CANT.cos();
    vec3(x.lerp(skin, rise), y, z)
}

fn rim(z: f32, s: f32, t: f32) -> Vec3 {
    let p = crown(z, s, 1.);
    let lower = crown(z, s, 0.995);
    let lean = (p.x - lower.x) / (p.y - lower.y);
    let a = t * FRAC_PI_2;
    // Leave the topside on its own tangent, then roll onto a level deck.
    p + vec3(
        0.031 * (lean * a.sin() * (1. - a.sin()) - s * (1. - a.cos())),
        0.031 * a.sin(),
        0.,
    )
}

const OPENING: f32 = 0.084;

// Upper and lower edges of the round-cornered aperture in the hull's
// curved coordinates. Fade out to regular rows away from the inlet.
fn courses(z: f32) -> [f32; 4] {
    let radius = OPENING_RADIUS;
    let x = ((z - INLET.z).abs() - OPENING + radius).clamp(0., radius);
    let arc = 0.107 - radius + (radius * radius - x * x).max(0.).sqrt();
    let cut = |normal: f32, dy: f32| {
        let y = INLET.y + CANT.cos() * (-0.025 + dy) + CANT.sin() * 0.017;
        let t = (y - rail_y(z)) / (sheer(z, 1.) - 0.031 - rail_y(z));
        normal.lerp(t, shoulder(z, 1.))
    };
    [0., cut(0.62, -arc), cut(0.83, arc + HINGE_RELIEF), 1.]
}

fn topsides(y: &mut Yard, s: f32) {
    // Carry each row continuously through the cheek and around the
    // aperture. A mismatched pair of curved edges makes a visible slit
    // in the hull when watching the plug from arm's length.
    let front = INLET.z - OPENING;
    let back = INLET.z + OPENING;
    let starboard = [(STEM, front, 64), (front, back, 48), (back, TRANSOM, 124)];
    let port = [(STEM, TRANSOM, 136)];
    let spans: &[_] = if s > 0. { &starboard } else { &port };
    for &(a, b, n) in spans {
        let at = |u: f32| a * (1. - u) + b * u;
        if s < 0. {
            y.patch(PEARL, [n, 3], Vec3::NEG_X, |u, t| crown(at(u), s, t));
        } else {
            for (i, ny) in [8, 3, 2].into_iter().enumerate() {
                if i == 1 && a == front {
                    continue;
                }
                y.patch(PEARL, [n, ny], Vec3::X, |u, t| {
                    let z = at(u);
                    let rows = courses(z);
                    // Put more of the lower strip's samples at the lip.
                    let t = if i == 0 { t + 0.6 * t * (1. - t) } else { t };
                    crown(z, s, rows[i].lerp(rows[i + 1], t))
                });
            }
        }
        y.patch(PEARL, [n, 6], Vec3::X * s + Vec3::Y, |u, t| {
            rim(at(u), s, t)
        });
        y.patch(PEARL, [n, 1], Vec3::Y, |u, t| {
            let z = at(u);
            rim(z, s, 1.).lerp(vec3(beam(z) * 0.792 * s, sheer(z, s), z), t)
        });
    }
}

fn sides(y: &mut Yard) {
    for s in SIDES {
        let out = Vec3::X * s;
        y.patch(KEEL, [44, 3], Vec3::NEG_Y, |u, t| {
            let z = station(u);
            keel(z).lerp(chine(z, s), t)
        });
        y.patch(HULL, [64, 6], out, |u, t| outer(station(u), s, t));
        // Two boot stripes pick up the changing rake of the bow.
        for (start, end, f) in [(0.122, 0.176, PEARL), (0.203, 0.220, BRONZE)] {
            y.patch(f, [64, 1], out, |u, t| {
                let z = station(u);
                outer(z, s, start + t * (end - start)) + out * 0.0025
            });
        }
        topsides(y, s);
        y.patch(PEARL, [118, 2], -out, |u, t| {
            let z = -1.009 + u * (TRANSOM + 1.009);
            vec3(beam(z) * 0.792 * s + 0.023 * t * s, sheer(z, s) * t, z)
        });
        // Raised rub rail with a polished insert over a dark EPDM extrusion.
        for (offset, dy, r, f) in [
            (0., 0., 0.023, INK),
            (0.019, 0.004, 0.008, STEEL),
            (0.019, -0.009, 0.004, TRIM),
        ] {
            let p: Vec<_> = (0..61)
                .map(|i| {
                    let z = station(i as f32 / 60.);
                    vec3(s * (beam(z) + offset), rail_y(z) + dy, z)
                })
                .collect();
            y.rail(f, &p, r);
        }
        for z in [STEM, TRANSOM] {
            let normal = if z < 0. { Vec3::NEG_Z } else { Vec3::Z };
            let cap = |p: Vec3, t: f32| p.with_x(p.x * t);
            y.patch(KEEL, [1, 1], normal, |u, v| {
                cap(keel(z).lerp(chine(z, s), v), u)
            });
            y.patch(HULL, [1, 6], normal, |u, v| cap(outer(z, s, v), u));
            y.patch(PEARL, [1, 3], normal, |u, v| cap(crown(z, s, v), u));
            y.patch(PEARL, [1, 6], normal, |u, v| cap(rim(z, s, v), u));
        }
    }
    // Finish the stem where the port and starboard rub rails meet.
    let p = vec3(0., rail_y(STEM), STEM + 0.016);
    y.pad(STEEL, p, vec3(0.081, 0.052, 0.047), 0.025);
}

fn width(z: f32) -> f32 {
    (beam(z) * 0.949 - 0.116).max(0.002)
}

fn start(x: f32) -> f32 {
    let (mut lo, mut hi) = (STEM, 0.08);
    for _ in 0..14 {
        let mid = (hi + lo) * 0.5;
        if width(mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

// A crowned foredeck with longitudinal strips run into a curved margin.
// The centre seam is interrupted by a king plank and locker latch.
fn foredeck(y: &mut Yard) {
    let surface = |x: f32, z: f32| sheer(z, -1.) + 0.019 * (1. - (x / beam(z)).powi(2));
    let deck = |u: f32, z: f32| {
        let x = (2. * u - 1.) * beam(z) * 0.892;
        vec3(x, surface(x, z), z)
    };
    y.patch(PEARL, [12, 24], Vec3::Y, |u, v| {
        deck(u, STEM + (0.095 - STEM) * v)
    });
    y.patch(PEARL, [12, 1], Vec3::Z, |u, v| {
        let p = deck(u, 0.095);
        p.with_y(v * p.y)
    });
    y.patch(CAULK, [16, 28], Vec3::Y, |u, v| {
        let z = -1.641 + v * 1.674;
        let x = (2. * u - 1.) * width(z);
        vec3(x, surface(x, z) + 0.003, z)
    });
    for i in -9_i32..=9 {
        let x = i as f32 * 0.088;
        let left = start((x - 0.041).abs()).max(-1.633);
        let right = start((x + 0.041).abs()).max(-1.633);
        let tint = TEAK[(i + 9) as usize % TEAK.len()];
        y.patch((3, tint), [3, 22], Vec3::Y, |u, v| {
            let x = x + (u - 0.5) * 0.082;
            let low = left + u * (right - left);
            let z = low + v * (0.024 - low);
            vec3(x, surface(x, z) + 0.006, z)
        });
    }
    for s in SIDES {
        let p: Vec<_> = (0..34)
            .map(|i| {
                let z = -1.624 + i as f32 * 0.050;
                let x = width(z) * s;
                vec3(x, surface(x, z) + 0.005, z)
            })
            .collect();
        y.rail((3, 0xae7646), &p, 0.013);
    }
    let p = vec3(0., surface(0., -1.13) + 0.008, -1.13);
    y.pad(INK, p, vec3(0.142, 0.009, 0.105), 0.027);
    y.pad(STEEL, p + Vec3::Y * 0.006, vec3(0.132, 0.008, 0.093), 0.025);
    y.tube(TRIM, p, p + Vec3::Y * 0.011, 0.029);
    y.tube(
        STEEL,
        p + vec3(-0.029, 0.013, 0.),
        p + vec3(0.029, 0.013, 0.),
        0.006,
    );
}

fn soles(y: &mut Yard) {
    // Inboard return on the transom, under the sunbed and step.
    y.pad(
        PEARL,
        vec3(0., 0.165, 3.993),
        vec3(1.637, 0.336, 0.09),
        0.029,
    );
    // Cockpit sole and swim platform use the same teak and dark caulking.
    for (w, depth, at, count, corner) in [
        (1.846, 3.98, vec3(0., FLOOR, 2.038), 21, 0.041),
        (1.835, 0.641, vec3(0., -0.132, 4.295), 21, 0.141),
        (0.239, 0.618, vec3(0.932, SILL.y, 0.948), 4, 0.024),
    ] {
        let inset = if at.z > 4. { 0.048 } else { 0.007 };
        y.pad(CAULK, at - Vec3::Y * 0.012, vec3(w, 0.016, depth), corner);
        let pitch = (w - 2. * inset) / count as f32;
        for i in 0..count {
            let x = pitch * (i as f32 - (count - 1) as f32 * 0.5);
            let edge = (x.abs() + pitch * 0.5 + corner - w * 0.5).max(0.);
            let dz = inset + corner - (corner * corner - edge * edge).max(0.).sqrt();
            let tint = TEAK[(i * 3 + i / 2) % 8];
            let p = at + vec3(x, -0.003, 0.);
            let length = depth - 2. * dz;
            y.pad((3, tint), p, vec3(pitch - 0.005, 0.006, length), 0.004);
            for j in 0..3 {
                let phase = i as f32 * 9.1 + j as f32 * 11.7;
                let dx = pitch * (j as f32 - 0.89) * 0.255;
                let grain = if j == 0 { 0xd3a476 } else { 0xa66f40 };
                y.patch((3, grain), [1, 6], Vec3::Y, |u, v| {
                    let bend = (phase + v * 6.1).sin() * 0.0023;
                    p + vec3(dx + bend + u * 0.0018, 0.0036, (v - 0.5) * length * 0.96)
                });
            }
        }
    }
    // A narrow tread above the folding ladder and recessed grab handles.
    y.pad(
        PEARL,
        vec3(0., -0.211, 4.282),
        vec3(1.857, 0.126, 0.676),
        0.148,
    );
    y.pad(
        INK,
        vec3(0., -0.26, 4.287),
        vec3(1.842, 0.056, 0.642),
        0.139,
    );
    for s in SIDES {
        y.rail(
            STEEL,
            &[
                vec3(0.53 * s, -0.136, 4.117),
                vec3(0.53 * s, -0.056, 4.118),
                vec3(0.53 * s, -0.025, 4.144),
                vec3(0.53 * s, -0.018, 4.222),
                vec3(0.53 * s, -0.022, 4.385),
                vec3(0.53 * s, -0.045, 4.426),
                vec3(0.53 * s, -0.135, 4.428),
            ],
            0.015,
        );
        let upright = vec3(0.178 * s, -0.283, 4.191);
        y.tube(STEEL, upright, upright + Vec3::Z * 0.37, 0.019);
    }
    for z in [4.243, 4.485] {
        y.pad(INK, vec3(0., -0.296, z), vec3(0.37, 0.047, 0.098), 0.018);
    }
}

pub(super) fn build(y: &mut Yard) {
    sides(y);
    foredeck(y);
    soles(y);
}
