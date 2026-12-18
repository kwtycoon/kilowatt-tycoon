//! Dressed balsam firs. At the edge of the lot individual whorls carry
//! snow on their outer tips. The high forest shares lighter silhouettes.
use super::*;
use bevy::light::NotShadowCaster;

pub(super) fn build(set: &mut Resort, grid: &SiteGrid, center: impl Fn(i32, i32) -> Vec3) {
    let mut rng = StdRng::seed_from_u64(1081);
    let material = set.materials.add(StandardMaterial {
        base_color_texture: Some(set.server.load("kw://v2/art/botany/balsam.ktx2")),
        alpha_mode: AlphaMode::Mask(0.42),
        perceptual_roughness: 0.9,
        reflectance: 0.24,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let trees: [[Handle<Mesh>; 4]; 3] =
        std::array::from_fn(|lod| std::array::from_fn(|i| set.meshes.add(tree(lod, i))));
    let mut place = |x: f32, z: f32, h: f32, rng: &mut StdRng| {
        let distance = x.hypot(z);
        let lod = if distance < 68. {
            0
        } else if distance < 121. {
            1
        } else {
            2
        };
        let i = rng.random_range(0..4);
        let y = mountain::ground(x, z);
        let base = vec3(x, y - 0.085, z);
        let width = h * rng.random_range(0.87..1.23);
        let mut instance = set.parent.spawn((
            Mesh3d(trees[lod][i].clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(base)
                .with_rotation(Quat::from_rotation_y(rng.random_range(-PI..PI)))
                .with_scale(vec3(width, h, width)),
        ));
        if distance < 58. {
            instance.insert(Obstacle::new(
                base + Vec3::Y * h * 0.5,
                h * 0.33,
                h,
                h * 0.33,
            ));
        }
        if lod == 2 {
            instance.insert(NotShadowCaster);
        }
    };
    for x in 0..grid.width {
        for y in 0..grid.height {
            if grid.get_content(x, y) == StreetTree {
                let pos = center(x, y);
                let h = if y == 15 && x % 2 == 1 {
                    10.91
                } else {
                    rng.random_range(4.7..8.1)
                };
                place(pos.x, pos.z, h, &mut rng);
            }
        }
    }
    for (x, z, h) in [
        (-44., -38., 14.),
        (-42., -43., 7.5),
        (-7., -50., 9.1),
        (-10., -49., 6.32),
        (15.9, -39., 6.8),
        (46.4, -38., 7.8),
        (16.81, -59.15, 7.15),
        (-47.5, 3., 12.4),
    ] {
        place(x, z, h, &mut rng);
    }
    // Jittered bands avoid a uniform line at the ski run and the tree line.
    let spacing = if cfg!(target_arch = "wasm32") {
        6.45
    } else {
        5.33
    };
    let count = (410. / spacing) as i32;
    for i in 0..count {
        for j in 0..count {
            let x = -204. + (i as f32 + rng.random_range(0.09..0.91)) * spacing;
            let z = -229. + (j as f32 + rng.random_range(0.09..0.91)) * spacing;
            let n = mountain::noise(vec2(x, z) * 0.045);
            if (x.abs() < 48. && (-58.0..39.).contains(&z))
                || ((10.0..34.).contains(&z) && x.abs() < 172.)
                || (z > 35. && z < 80. && x.abs() < 31.)
                || trail::clearance(x, z) < 5.2
                || village::in_town(x, z)
                || (x > 31. && x < 49. && (-32.0..-11.).contains(&z))
                || (x.abs() > 129. && rng.random_bool(0.48))
                || n < -0.54
            {
                continue;
            }
            let t = (-z - mountain::BASE) / mountain::RUN;
            if (-0.1..1.03).contains(&t)
                && ((x - mountain::center(t)).abs() < 13.9 + 1.9 * n
                    || (x - sport::lift_x(t)).abs() < 6.35)
            {
                continue;
            }
            let level = mountain::ground(x, z);
            if level > rng.random_range(59.0..94.0) {
                continue;
            }
            let h = rng.random_range(6.7..14.5) * (1. - 0.49 * ramp(35., 82., level));
            place(x, z, h, &mut rng);
        }
    }
}

// A thin dark bough and a shorter soft snowcap share one atlas and one
// draw. The two edges curl down from the spine to catch low winter sun.
#[derive(Default)]
struct Fir {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Fir {
    fn vertex(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], col: Vec3) {
        self.points.push(p.to_array());
        self.normals.push(n.normalize().to_array());
        self.uv.push(uv);
        self.colors.push(col.extend(1.).to_array());
    }
    fn connect(&mut self, start: u32, stride: u32) {
        let (a, b, c, d) = (start, start + stride, start + stride + 1, start + 1);
        self.indices.extend([a, b, c, a, c, d]);
    }
    fn finish(self) -> Mesh {
        Mesh::new(
            bevy::render::render_resource::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(bevy::mesh::Indices::U32(self.indices))
    }
}

fn tree(lod: usize, variant: usize) -> Mesh {
    let mut rng = StdRng::seed_from_u64(5702 + variant as u64 * 91);
    let mut mesh = Fir::default();
    let fir = linear([0x205649, 0x16403b, 0x305346, 0x2a5249][variant]);
    let white = linear(SNOW);
    let trunk = linear(BARK);
    let rings = [16, 13, 9][lod];
    let radius = 0.169 + variant as f32 * 0.009;
    let base = rng.random_range(0.098..0.168);
    for j in 0..=6 {
        let a = j as f32 * TAU / 6.;
        let dir = vec3(a.cos(), 0., a.sin());
        for (h, r) in [(-0.07, 0.017), (0.949, 0.005)] {
            mesh.vertex(Vec3::Y * h + dir * r, dir, [0.024; 2], trunk);
        }
        if j > 0 {
            mesh.connect((j - 1) * 2, 2);
        }
    }
    for j in 0..rings {
        let u = j as f32 / rings as f32;
        let y = base + u * (1. - base);
        let width = radius * (1. - u * 0.922).powf(0.91) * rng.random_range(0.87..1.117);
        let arms = [10, 8, 6][lod];
        let mut angle = rng.random_range(-PI..PI);
        let needles = fir * (0.73 + 0.83 * u);
        let segments = [4, 2, 1][lod];
        for _ in 0..arms {
            angle += TAU / arms as f32 + rng.random_range(-0.145..0.145);
            let axis = vec3(angle.cos(), 0., angle.sin());
            let side = Vec3::Y.cross(axis);
            let reach = width * rng.random_range(0.77..1.31);
            let bend = rng.random_range(-0.201..0.201);
            let sag = reach * rng.random_range(0.38..0.763);
            let limb = reach * (PI / arms as f32) * 1.97;
            let drift = rng.random_range(0.024..0.071);
            let cover = rng.random_range(0.61..1.);
            let cap = white * rng.random_range(0.871..1.143);
            let row = if rng.random_bool(0.5) { 0. } else { 0.5 };
            let face = if rng.random_bool(0.5) { 1. } else { -1. };
            for layer in [0, 1] {
                if layer == 1 && rng.random_bool(0.133) {
                    continue;
                }
                let snow = layer == 1;
                let root = mesh.points.len() as u32;
                for step in 0..=segments {
                    let t = step as f32 / segments as f32;
                    let a = if snow { t * 0.938 } else { t };
                    let mid = Vec3::Y * (y + drift * (1. - a) - sag * a * a)
                        + axis * reach * a
                        + side * (bend * reach * a * a);
                    let w = limb * (0.486 + 0.632 * (PI * 0.83 * a).sin());
                    let height = (0.012 + cover * 0.022) * (1. - 0.64 * u);
                    for i in 0..3 {
                        let f = i as f32 - 1.;
                        let edge = f.abs();
                        let pos = if snow {
                            mid + side * w * f * (cover * 0.606 + 0.283)
                                + Vec3::Y * height * (1. - 0.78 * edge)
                        } else {
                            mid + side * w * f - Vec3::Y * edge * height * (0.72 + t * 0.69)
                        };
                        let normal = axis * (0.29 + 1.42 * t) + Vec3::Y + side * (0.809 * f);
                        let tint = if snow {
                            cap * (1. - 0.243 * edge) * (0.78 + 0.22 * t)
                        } else {
                            needles * (0.431 + 0.62 * t + 0.15 * edge)
                        };
                        let uv = [
                            layer as f32 * 0.5 + 0.25 + f * face * 0.241,
                            row + 0.011 + 0.477 * t,
                        ];
                        mesh.vertex(pos, normal, uv, tint);
                    }
                    if step > 0 {
                        let start = root + (step - 1) * 3;
                        mesh.connect(start, 3);
                        mesh.connect(start + 1, 3);
                    }
                }
            }
        }
    }
    mesh.finish()
}
