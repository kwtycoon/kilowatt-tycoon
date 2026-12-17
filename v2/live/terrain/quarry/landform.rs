//! Bench cuts, spoil heaps and haul roads. The faces share station samples
//! at the toe and crest so the terracing holds together at ground level.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};
use std::collections::HashMap;

pub(in crate::live) mod aggregate;

#[derive(Default)]
struct Surface {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn linear(tint: u32) -> Vec3 {
    let c = lot::color(tint).to_linear();
    vec3(c.red, c.green, c.blue)
}

impl Surface {
    fn quad(&mut self, points: [Vec3; 4], shades: [Vec3; 4]) {
        let [a, b, c, d] = points;
        let n = (c - a).cross(d - b).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let id = self.points.len() as u32;
        self.points.extend(points.map(|p| p.to_array()));
        self.normals.extend([n.to_array(); 4]);
        self.colors.extend(shades.map(|v| v.extend(1.).to_array()));
        self.indices
            .extend([id, id + 1, id + 2, id, id + 2, id + 3]);
    }

    fn mesh(self, metres: f32) -> Mesh {
        self.blended(metres, 0.)
    }

    // A midpoint across adjacent fracture normals removes the mirrored
    // facets at a shared vertex. Keep the UV projection of the original
    // face so an overhang never stretches the mineral texture vertically.
    fn blended(mut self, metres: f32, weight: f32) -> Mesh {
        let uv = self
            .points
            .iter()
            .zip(&self.normals)
            .map(|(&[x, y, z], &[nx, ny, _])| {
                let (u, v) = if ny.abs() > 0.64 {
                    (x, z)
                } else if nx.abs() > 0.64 {
                    (z, -y)
                } else {
                    (x, -y)
                };
                [u / metres, v / metres]
            })
            .collect::<Vec<_>>();
        if weight > 0. {
            let mut sums = HashMap::new();
            for (p, &normal) in self.points.iter().zip(&self.normals) {
                *sums.entry(p.map(f32::to_bits)).or_insert(Vec3::ZERO) += Vec3::from_array(normal);
            }
            for (p, normal) in self.points.iter().zip(&mut self.normals) {
                let smooth = sums[&p.map(f32::to_bits)].normalize_or_zero();
                let orig = Vec3::from_array(*normal);
                *normal = orig.lerp(smooth, weight).normalize_or(orig).to_array();
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices));
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        if !cfg!(target_arch = "wasm32") {
            mesh.generate_tangents().expect("quarry UV");
        }
        mesh
    }
}

pub(super) fn build(yard: &mut Yard, trees: &mut streets::Trees, lanes: &[Vec3]) {
    let mut rng = StdRng::seed_from_u64(32576);
    let mut walls = Surface::default();
    let mut gravel = Surface::default();
    let mut soil = Surface::default();
    benches(&mut walls, trees, &mut rng);
    yard.surface(
        walls.blended(13.8, 0.58),
        StandardMaterial {
            perceptual_roughness: 0.92,
            reflectance: 0.2,
            ..masonry(yard.server, "quarry")
        },
    );
    floor(&mut soil);
    yard.surface(
        soil.mesh(5.5),
        StandardMaterial {
            perceptual_roughness: 0.94,
            reflectance: 0.19,
            ..masonry(yard.server, "granite")
        },
    );
    for pile in STOCK {
        gravel_heap(&mut gravel, pile, &mut rng);
    }
    yard.surface(
        gravel.blended(4.7, 0.871),
        plant_surface(yard.server, "gravel"),
    );
    slab(yard, lanes);
    scatter(yard, &mut rng);
    trails(yard, lanes, &mut rng);
}

// Millimetre rebates catch the sun at each saw cut. Dust darkens the
// edges and the twin contact patches follow the centres of the real bays.
fn slab(yard: &mut Yard, lanes: &[Vec3]) {
    let mut slab = Surface::default();
    let mut rng = StdRng::seed_from_u64(872);
    let samples = if cfg!(target_arch = "wasm32") { 10 } else { 20 };
    for i in 0..24 {
        for j in 0..5 {
            let cx = -45. + 4. * i as f32;
            let cz = -6. + 4. * j as f32;
            let tone =
                linear([0xd2cdbf, 0xc9c4b9, 0xcfc8ba, 0xd9d2c5, 0xd0c8b8][rng.random_range(0..5)]);
            let axis = lanes
                .iter()
                .min_by_key(|p| ((p.x - cx).abs() * 10.) as u32)
                .map_or(99., |p| p.x);
            let slab_offset = |k: usize| {
                if k == 0 {
                    -1.991
                } else if k == samples + 2 {
                    1.991
                } else {
                    ((k - 1) as f32 / samples as f32 - 0.5) * 3.943
                }
            };
            let mut prev = None;
            for a in 0..=samples + 2 {
                let x = slab_offset(a);
                let row = std::array::from_fn::<_, 9, _>(|b| {
                    let z: f32 = [
                        -1.991, -1.971, -1.516, -0.868, 0., 0.868, 1.516, 1.971, 1.991,
                    ][b];
                    let d = 1.991 - x.abs().max(z.abs());
                    let top = if d < 0.003 { -0.0026 } else { 0. };
                    let p = vec3(cx + x, top, cz + z);
                    let line = (p.x - axis).abs() - 1.398 - 0.092 * (p.z * 0.5 + axis).sin();
                    let powder = (1. - (line / 0.734).powi(2)).max(0.)
                        * (0.085
                            + 0.127 * (p.z * 0.614 + p.x * 6.45).cos().abs()
                            + 0.117 * rng.random::<f32>());
                    let grit = 0.122 * ((p.z - 2.).abs() / 10.).powf(6.);
                    let dirt = vec3(0.19, 0.103, 0.057);
                    let shade = tone.lerp(dirt, grit + powder)
                        * if d < 0.003 {
                            0.432
                        } else if d < 0.056 {
                            0.892
                        } else {
                            1.
                        };
                    (p, shade)
                });
                if let Some(last) = prev {
                    let last: [(Vec3, Vec3); 9] = last;
                    for k in 0..8 {
                        let strip = [last[k], last[k + 1], row[k + 1], row[k]];
                        slab.quad(strip.map(|p| p.0), strip.map(|p| p.1));
                    }
                }
                prev = Some(row);
            }
        }
    }
    yard.surface(
        slab.mesh(3.63),
        StandardMaterial {
            perceptual_roughness: 0.769,
            reflectance: 0.26,
            ..masonry(yard.server, "apron")
        },
    );
}

const STEPS: usize = if cfg!(target_arch = "wasm32") {
    288
} else {
    432
};
const LIFTS: usize = 5;

// Radius along a rounded rectangle, with fractures that persist vertically
// and a long diagonal access cut running east along the north wall.
fn survey(i: usize, lift: usize) -> (Vec3, Vec3, f32) {
    let t = TAU * ((i % STEPS) as f32 / STEPS as f32);
    let (s, c) = t.sin_cos();
    let ray = vec3(c, 0., s);
    let a = lift as f32;
    let r = ((c / 106.).powi(4) + (s / 85.).powi(4)).powf(-0.25);
    let rim = 6.5 * (t * 5. + a * 0.56).cos()
        + 3.45 * (t * 11. + 0.47 * a).sin()
        + 1.48 * (t * 23. + a).sin();
    let wall = ray * (r + rim + 17.3 * a);
    let h = (8.9 + 2.3 * (t * 3. + 0.27 * a).sin() + 1.33 * (t * 5.).cos() - s * 2.15) * a;
    let ramp = if s < 0. {
        ((c + 0.8) * 0.64).clamp(0., 1.) * 8.2
    } else {
        0.
    };
    let height = h + ramp * (1. - s.abs().powi(7)) * s.abs();
    (wall.with_y(height), ray, t)
}

fn benches(rock: &mut Surface, trees: &mut streets::Trees, rng: &mut StdRng) {
    // Weathered red clay at the crest, darker seams and exposed grey
    // stone where the wall has been cut recently.
    let colors = [
        0xc77f50, 0xb5613c, 0x884c37, 0xad7557, 0xb96c47, 0xe6a06c, 0x905941,
    ]
    .map(linear);
    let seam = [
        0xbab1a2, 0x96887f, 0x726763, 0x958375, 0x988371, 0xc4aa97, 0x786359,
    ]
    .map(linear);
    for lift in 0..LIFTS {
        let mut previous = None;
        let mut first = None;
        for i in 0..=STEPS {
            let (mut toe, ray, t) = survey(i, lift);
            let (next, _, _) = survey(i, lift + 1);
            if lift == 0 {
                toe.y = -0.42;
            }
            let grey = (0.47 + (t * 4. + 1.71 * lift as f32).cos() * 0.49 + (t * 14.).sin() * 0.22)
                .clamp(0., 1.);
            let height = next.y - toe.y;
            let depth = next.distance(toe.with_y(next.y));
            let origin = toe + ray * rng.random_range(-1.2..0.72);
            let face = origin + ray * (depth * 0.35 + rng.random_range(-0.65..1.02));
            let crest = face.with_y(next.y + 0.16);
            let strata = [
                toe,
                origin + ray * 1.93 + Vec3::Y * (0.22 * height),
                face.with_y(toe.y + 0.32 * height) - ray * 1.74,
                face.with_y(toe.y + 0.585 * height) - ray * 1.54,
                face.with_y(toe.y + 0.68 * height) - ray * 0.83,
                face.with_y(toe.y + 0.92 * height) - ray * 0.96,
                crest,
                next,
            ];
            let mut section = strata;
            let tangent = Vec3::Y.cross(ray);
            for p in &mut section[1..6] {
                *p += ray * rng.random_range(-0.694..0.708)
                    + tangent * rng.random_range(-0.552..0.552);
                p.y += rng.random_range(-0.31..0.39);
            }
            if let Some(start) = first {
                if i == STEPS {
                    section = start;
                }
            } else {
                first = Some(section);
            }
            if let Some(last) = previous {
                let last: [Vec3; 8] = last;
                for j in 0..7 {
                    let tone = colors[j].lerp(seam[j], grey) * rng.random_range(0.89..1.079);
                    let bottom = tone.lerp(
                        colors[j.saturating_sub(1)].lerp(seam[j.saturating_sub(1)], grey),
                        0.278,
                    ) * [0.55, 0.72, 0.89, 0.74, 1., 0.87, 1.14][j];
                    let top = if j == 6 {
                        tone * 0.46
                    } else {
                        tone.lerp(colors[j + 1].lerp(seam[j + 1], grey), 0.264) * 1.024
                    };
                    // increasing theta at +X points towards +Z; +Z x +Y
                    // faces into the cut and +Z x +X faces up the bench.
                    rock.quad(
                        [last[j], section[j], section[j + 1], last[j + 1]],
                        [bottom, bottom, top, top],
                    );
                }
            }
            if i < STEPS && lift == LIFTS - 1 && rng.random_bool(0.155) {
                let p = section[6].lerp(section[7], 0.52);
                trees.plant(p - Vec3::Y * 0.5, rng, SiteArchetype::Dirtworks, i);
            }
            previous = Some(section);
        }
    }
}

// Each belt ends over the crown of a different grade of material. Sizes
// are radii and height. The last piles mark the working faces of the pit.
#[derive(Clone, Copy)]
struct Pile(f32, f32, f32, f32, f32, u32);
const STOCK: [Pile; 22] = [
    Pile(1.59, -32.42, 5.8, 3.941, 5.884, 0xef995e),
    Pile(64.99, -36.55, 5.751, 3.687, 6.926, 0xfbaf72),
    Pile(-25.72, 52.371, 7.4, 4.126, 6.298, 0xeaa265),
    Pile(-60., -50., 18., 11.4, 14., 0xfff4dd),
    Pile(-47., -58., 12., 7.4, 9., 0xdec1a3),
    Pile(-39., -46., 11.5, 6.75, 9., 0xc2c5c7),
    Pile(12., -63., 13., 8.45, 12., 0xffffff),
    Pile(34., -61., 17., 10.3, 13., 0xccc6ba),
    Pile(47., -57., 13., 8.7, 11., 0xb2b5bc),
    Pile(77., -43., 21., 10.4, 14., 0xf3a579),
    Pile(86., -55., 16., 8.3, 11., 0xf39466),
    Pile(86., -5., 9., 5.2, 15., 0xcca980),
    Pile(-92., -32., 14., 10.4, 17., 0xf7ae7a),
    Pile(-86., -18., 10., 6.2, 10., 0xd38b63),
    Pile(-85., 46., 14., 7.2, 10., 0xe8a76b),
    Pile(-61., 57., 18., 9.35, 14., 0xe3c69e),
    Pile(-46., 63., 15., 8.4, 11., 0xd8b58c),
    Pile(-23., 65., 18., 10.8, 13., 0xda9358),
    Pile(31., 60., 13., 7.1, 9., 0xfbb683),
    Pile(41., 69., 17., 9.84, 13., 0xfcb283),
    Pile(66., 50., 14., 8.6, 14., 0xd3b29c),
    Pile(77., 46., 12., 7.6, 12., 0xb1a490),
];

fn gravel_heap(out: &mut Surface, pile: Pile, rng: &mut StdRng) {
    let Pile(x, z, rx, h, rz, shade) = pile;
    let center = vec3(x, 0., z);
    let peak = center
        + vec3(
            rx * rng.random_range(-0.118..0.135),
            h,
            rz * rng.random_range(-0.137..0.112),
        );
    let color = linear(shade);
    let mut last = None;
    let mut first = None;
    for i in 0..=68 {
        let t = i as f32 * TAU / 68.;
        let ray = vec3(rx * t.sin(), 0., rz * t.cos());
        let scale = 1.
            + (t * 5. + x).sin() * 0.073
            + (t * 3. + z).cos() * 0.065
            + rng.random_range(-0.06..0.06);
        let base = center + ray * scale;
        let mut strip = [0., 0.13, 0.31, 0.54, 0.71, 0.89, 0.953, 1.].map(|f| base.lerp(peak, f));
        let bluff = (t * 3. + x + z).sin().max(0.).powi(4);
        strip[1] += ray * bluff * 0.134;
        strip[2] += ray * 0.187 * bluff - Vec3::Y * (bluff * 0.589);
        strip[3] += ray * 0.117 * bluff;
        strip[4] -= ray * (0.018 * (7. * t + z).sin());
        strip[5] += ray * (0.086 + 0.041 * (z * 2. + t).sin());
        strip[6] += ray * 0.097;
        strip[0] += ray * 0.21 - Vec3::Y * 0.14;
        for v in &mut strip[1..7] {
            *v += ray * rng.random_range(-0.027..0.027) + Vec3::Y * rng.random_range(-0.14..0.12);
        }
        strip[7] = peak;
        if i == 0 {
            first = Some(strip);
        }
        if i == 68 {
            strip = first.unwrap();
        }
        if let Some(prev) = last {
            let prev: [Vec3; 8] = prev;
            let striation = 1. + 0.118 * (t * 6. + x * 0.112).cos();
            for level in 0..7 {
                let high = color * striation * rng.random_range(0.921..1.048);
                let low = high * if level == 0 { 0.52 } else { 0.96 };
                out.quad(
                    [prev[level], strip[level], strip[level + 1], prev[level + 1]],
                    [low, low, high, high],
                );
            }
        }
        last = Some(strip);
    }
}

// Work all the way out to the first cut. Break up the road edge in world
// space so the reveal from a high camera isn't a straight texture seam.
fn floor(out: &mut Surface) {
    let ochre = vec3(0.894, 0.53, 0.445);
    let dust = vec3(0.951, 0.852, 0.801);
    let point = |i: i32, j: i32| {
        let x = i as f32 * 2.5;
        let z = j as f32 * 2.5;
        let large = (x * 0.047 + z * 0.12).sin() + (x * 0.103 - z * 0.063).sin();
        let small = (x * 0.961 + z * 0.27).sin() * (z * 1.827 - x * 0.39).cos();
        let marbling = large * 0.16 + small * 0.135;
        let haul = (z - 28.)
            .abs()
            .min((z + 20.).abs())
            .min((z + 34.5).abs())
            .min((x - 58.).abs().max(z.abs() - 20.));
        let shoulder = (1.4 - haul * 0.22 + marbling).clamp(0., 1.);
        let apron = ((14.3 - (z - 2.7).abs()).min(52. - x.abs()) * 0.21 + marbling).clamp(0., 1.);
        let ground = ochre.lerp(dust, shoulder.max(apron) * 0.88) * (0.93 + marbling * 0.48);
        (vec3(x, -0.012, z), ground)
    };
    for i in -48..48 {
        for j in -40..40 {
            let quad = [
                point(i, j),
                point(i, j + 1),
                point(i + 1, j + 1),
                point(i + 1, j),
            ];
            out.quad(quad.map(|p| p.0), quad.map(|p| p.1));
        }
    }
}

// Left and right twin tracks. The slight offset between chevrons continues
// through turns; a rigid stamped texture would shear in the inside rut.
fn tracks(soil: &mut Surface, path: &[Vec3], y: f32, rng: &mut StdRng) {
    let edge = vec3(1.11, 0.76, 0.568);
    let recess = vec3(0.567, 0.396, 0.324);
    let tread = vec3(0.38, 0.292, 0.255);
    for side in SIDES {
        let mut prev = None;
        let mut odometer = 0.;
        for (i, &p) in path.iter().enumerate() {
            let d = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize();
            let cross = Vec3::Y.cross(d);
            let axis = p.with_y(y) + cross * (side * 1.403);
            let shoulder = rng.random_range(0.483..0.653);
            let strip = [-shoulder, -0.354, 0., 0.341, shoulder].map(|x| axis + cross * x);
            if let Some(last) = prev {
                let last: [Vec3; 5] = last;
                let tint = rng.random_range(0.86..1.2);
                let colors = [
                    edge * 0.8,
                    recess * tint,
                    recess * 0.78,
                    recess * tint,
                    edge * 0.9,
                ];
                for j in 0..4 {
                    let a = colors[j];
                    let b = colors[j + 1];
                    soil.quad([last[j], strip[j], strip[j + 1], last[j + 1]], [a, a, b, b]);
                }
                let near = last[2];
                let seg = axis - near;
                let len = seg.length();
                while odometer < len {
                    let at = near + seg * (odometer / len) + Vec3::Y * 0.003;
                    if rng.random_bool(0.862) {
                        let lead = at - d * 0.054 + cross * 0.028;
                        for s in SIDES {
                            let far = lead + cross * s * 0.353 + d * 0.119;
                            let slope = d * 0.11;
                            let mut stamp = [lead, lead + slope, far + slope, far];
                            if s < 0. {
                                stamp.reverse();
                            }
                            soil.quad(stamp, [tread * rng.random_range(0.69..1.25); 4]);
                        }
                    }
                    odometer += 0.338;
                }
                odometer -= len;
            }
            prev = Some(strip);
        }
    }
}

fn trails(yard: &mut Yard, lanes: &[Vec3], rng: &mut StdRng) {
    let mut soil = Surface::default();
    for (j, z) in [28., -20., -34.5, 50.].into_iter().enumerate() {
        let path: Vec<_> = (-101..101)
            .map(|i| {
                let x = i as f32;
                let bend = (x.abs() - 56.).max(0.) * 0.03;
                vec3(
                    x,
                    0.,
                    z + 0.23 * (x * 0.13 + z).sin()
                        + bend * bend * 8. * if j == 3 { -1. } else { 1. },
                )
            })
            .collect();
        tracks(&mut soil, &path, -0.009, rng);
    }
    // The loaded trucks pass the crusher parallel to the apron. Old
    // wheel ruts shoulder the drop into the turnaround at the east end.
    let haul: Vec<_> = (-48..50)
        .map(|i| {
            let x = i as f32;
            vec3(
                x,
                0.,
                -13.754 + 0.237 * (x * 0.24).sin() + 0.789 * (x * 0.058).cos(),
            )
        })
        .collect();
    tracks(&mut soil, &haul, -0.006, rng);
    for (i, p) in lanes.iter().enumerate() {
        for entry in [true, false] {
            // Quarter circles joining the queue, charging island and outbound lane.
            let mut path = Vec::new();
            for j in 0..=17 {
                let t = (j as f32 / 17.) * FRAC_PI_2;
                path.push(if entry {
                    vec3(p.x - 9. + 9. * t.sin(), 0., 19. + 9. * t.cos())
                } else {
                    vec3(p.x + 9. - 9. * t.cos(), 0., -11. - 9. * t.sin())
                });
            }
            if entry {
                path.push(vec3(p.x, 0., 12.25));
            } else {
                path.insert(0, vec3(p.x, 0., -8.25));
            }
            tracks(&mut soil, &path, -0.004 + 0.00023 * i as f32, rng);
        }
    }
    let exit: Vec<_> = (0..=65)
        .map(|i| {
            let t = PI * i as f32 / 65.;
            vec3(52. + 12. * t.sin(), 0., -20. + 24. * (1. - t.cos()))
        })
        .collect();
    tracks(&mut soil, &exit, -0.002, rng);
    yard.surface(
        soil.mesh(4.5),
        StandardMaterial {
            perceptual_roughness: 0.88,
            reflectance: 0.23,
            ..masonry(yard.server, "granite")
        },
    );
}

// Accumulations of loose rock at the toes, with progressively smaller
// fragments away from the face. Share a mesh and a material across heaps.
fn scatter(yard: &mut Yard, rng: &mut StdRng) {
    let mut debris = Surface::default();
    let n = if cfg!(target_arch = "wasm32") { 24 } else { 43 };
    for Pile(x, z, rx, h, rz, tint) in STOCK {
        for _ in 0..n {
            let t = rng.random_range(0.0..TAU);
            let spread = rng.random_range(0.85..1.246);
            let offset = vec3(rx * t.sin(), 0., rz * t.cos()) * spread;
            let r = rng.random_range(0.062..0.684) * (1.79 - spread);
            let pos = vec3(x, h * (1. - spread).max(0.) * 0.934, z) + offset;
            if pos.z.abs() < 25.1 && pos.x.abs() < 61. {
                continue;
            }
            let color = linear(tint) * rng.random_range(0.288..0.812);
            fragment(&mut debris, pos, r, color, rng);
        }
    }
    for i in 0..STEPS {
        let (p, ray, _) = survey(i, 0);
        let r = rng.random_range(0.224..2.03);
        let pos = p.with_y(r * 0.1) - ray * rng.random_range(-0.42..2.55);
        let color = linear(if i % 3 == 0 { 0x99765b } else { 0x85614a });
        fragment(&mut debris, pos, r, color, rng);
    }
    yard.surface(
        debris.mesh(2.3),
        StandardMaterial {
            perceptual_roughness: 0.98,
            reflectance: 0.16,
            ..masonry(yard.server, "quarry")
        },
    );
}

fn fragment(s: &mut Surface, p: Vec3, r: f32, tint: Vec3, rng: &mut StdRng) {
    let axis = Quat::from_euler(
        EulerRot::YXZ,
        rng.random_range(0.0..PI),
        rng.random_range(-0.267..0.347),
        rng.random_range(-0.32..0.244),
    );
    let size = vec3(
        r,
        r * rng.random_range(0.48..1.31),
        r * rng.random_range(0.649..1.438),
    );
    let mut bottom = [Vec3::ZERO; 5];
    let mut top = bottom;
    for i in 0..5 {
        let t = i as f32 * TAU / 5.;
        let ray = vec3(t.sin(), 0., t.cos());
        bottom[i] = p + axis * (size * (ray * rng.random_range(0.837..1.19) - Vec3::Y * 0.31));
        top[i] = p + axis
            * (size
                * (ray * rng.random_range(0.381..0.786)
                    + Vec3::Y * rng.random_range(0.228..0.608)));
    }
    let tip = p + axis * (size * vec3(0.17, 0.798, 0.058));
    for i in 0..5 {
        let j = (i + 1) % 5;
        let c = tint * rng.random_range(0.78..1.12);
        s.quad(
            [bottom[i], bottom[j], top[j], top[i]],
            [c * 0.49, c * 0.49, c, c],
        );
        s.quad([top[i], top[j], tip, top[i]], [c, c, tint, c]);
    }
}
