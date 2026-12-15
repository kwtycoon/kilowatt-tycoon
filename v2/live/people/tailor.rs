use super::*;
mod devices;
// The shapes on each articulated part share one vertex-coloured mesh.
#[derive(Default)]
struct Part(Option<Mesh>);

impl Part {
    // Helmet shell and visor. Each ring specifies elevation, width and depth
    // radii, and a fore/aft offset. Adjacent rings give smooth normals.
    fn cut(&mut self, profile: &[(f32, f32, f32, f32)], color: u32) {
        use bevy::{
            asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology,
        };
        const N: usize = 48;
        let mut vertices = Vec::new();
        let mut normals = Vec::new();
        let mut uv = Vec::new();
        let mut indices = Vec::new();
        for (i, &(_, width, depth, _)) in profile.iter().enumerate() {
            for k in 0..N {
                let angle = TAU * k as f32 / N as f32;
                let (s, c) = angle.sin_cos();
                let at = |j: usize| {
                    let (y, w, d, bias) = profile[j];
                    vec3(s * w, y, c * d + bias)
                };
                let along = at((i + 1).min(profile.len() - 1)) - at(i.saturating_sub(1));
                let normal = vec3(width * c, 0., -depth * s)
                    .cross(along)
                    .normalize_or_zero();
                vertices.push(at(i).to_array());
                normals.push(normal.to_array());
                uv.push([k as f32 / N as f32, i as f32 / profile.len() as f32]);
                if i > 0 {
                    let a = ((i - 1) * N + k) as u32;
                    let b = ((i - 1) * N + (k + 1) % N) as u32;
                    indices.extend([a, b, a + N as u32, b, b + N as u32, a + N as u32]);
                }
            }
        }
        let top = ((profile.len() - 1) * N) as u32;
        for i in 1..N as u32 - 1 {
            indices.extend([0, i + 1, i, top, top + i, top + i + 1]);
        }
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(indices));
        self.add(mesh, [0.; 3], [1.; 3], color);
    }
    // A curved face shield ending at the two pivot discs. Its narrow rubber
    // seal continues around the rim independently of the reflective plastic.
    fn shield(&mut self, seal: bool) {
        use bevy::{
            asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology,
        };
        const STEPS: usize = 48;
        let mut p = Vec::new();
        let mut n = Vec::new();
        let mut film = Vec::new();
        let mut indices = Vec::new();
        for row in 0..=12 {
            let v = row as f32 / 12.;
            for col in 0..=STEPS {
                let a = (2. * col as f32 / STEPS as f32 - 1.) * if seal { 1.63 } else { 1.58 };
                let (s, c) = a.sin_cos();
                let edge = s.abs().powi(4);
                let half = (if seal { 0.066 } else { 0.058 }) - edge * 0.028;
                let y = 0.144 + edge * 0.012 + (v * 2. - 1.) * half;
                let inset = if seal { 0. } else { 0.003 };
                let radius = 0.142 + inset + 0.006 * (v * TAU * 0.5).sin();
                let bias = 0.098 - 0.127 * (y - 0.086);
                let depth = 0.186 + inset - 0.102 * (y - 0.086);
                p.push([s * radius, y, bias + c * depth]);
                // A neutral smoke film darkens the top of the eye port.
                // The environment and clear coat supply actual reflections.
                let tint = (1. - v).powf(0.73) * (1. - 0.72 * edge);
                film.push(if seal {
                    [0.0037, 0.0047, 0.006, 1.]
                } else {
                    [
                        0.006 + tint * 0.033,
                        0.014 + tint * 0.054,
                        0.024 + tint * 0.068,
                        1.,
                    ]
                });
                n.push(
                    vec3(s * depth, 0.025 * c + 0.02 * (v - 0.5), c * radius)
                        .normalize()
                        .to_array(),
                );
                if row > 0 && col > 0 {
                    let b = p.len() as u32 - 1;
                    let a = b - STEPS as u32 - 1;
                    indices.extend([a - 1, a, b - 1, a, b, b - 1]);
                }
            }
        }
        let uv = vec![[0.; 2]; p.len()];
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, film)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(indices));
        self.merge(mesh);
    }
    fn add(&mut self, mut mesh: Mesh, center: [f32; 3], size: [f32; 3], hex: u32) {
        let c = lot::color(hex).to_linear();
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![[c.red, c.green, c.blue, 1.]; mesh.count_vertices()],
        );
        mesh.transform_by(Transform::from_translation(center.into()).with_scale(size.into()));
        self.merge(mesh);
    }
    fn merge(&mut self, mesh: Mesh) {
        if let Some(part) = &mut self.0 {
            part.merge(&mesh).expect("triangle meshes");
        } else {
            self.0 = Some(mesh);
        }
    }
    /// Small stamped lips and reflectors sit on the shell at their actual
    /// local curvature. Taper the last two millimetres into the paint.
    fn trim(
        &mut self,
        profile: &[(f32, f32, f32, f32)],
        yaw: f32,
        half: f32,
        y: [f32; 2],
        lift: f32,
        color: u32,
    ) {
        use bevy::{
            asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology,
        };
        let mut verts = Vec::new();
        let mut idx = Vec::new();
        let count = (half * 24.).ceil() as u32 + 4;
        let bevel = (y[1] - y[0]).min(0.008) * 0.27;
        for (row, h) in [y[0], y[0] + bevel, y[1] - bevel, y[1]]
            .into_iter()
            .enumerate()
        {
            let i = profile
                .partition_point(|p| p.0 < h)
                .clamp(1, profile.len() - 1);
            let (a, w, d, z) = profile[i - 1];
            let (b, r, l, u) = profile[i];
            let t = (h - a) / (b - a);
            for k in 0..=count {
                let rim = row == 0 || row == 3;
                let offset = if rim || k == 0 || k == count {
                    0.0003
                } else {
                    lift
                };
                let span = if rim { half - 0.014 } else { half };
                let (s, c) = (yaw + (k as f32 * 2. / count as f32 - 1.) * span).sin_cos();
                verts.push([
                    s * (w.lerp(r, t) + offset),
                    h,
                    z.lerp(u, t) + c * (d.lerp(l, t) + offset),
                ]);
                if k > 0 && row > 0 {
                    let b = verts.len() as u32 - 1;
                    let a = b - count - 1;
                    idx.extend([a - 1, a, b - 1, a, b, b - 1]);
                }
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; verts.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, verts)
        .with_inserted_indices(Indices::U32(idx));
        mesh.compute_smooth_normals();
        self.add(mesh, [0.; 3], [1.; 3], color);
    }
    fn hinge(&mut self, center: [f32; 3], radius: f32, color: u32) {
        let mut hub = Cylinder::new(radius, 0.007).mesh().resolution(32).build();
        hub.rotate_by(Quat::from_rotation_z(TAU * 0.25));
        self.add(hub, center, [1.; 3], color);
    }
    fn block(&mut self, center: [f32; 3], size: [f32; 3], color: u32) {
        self.add(Cuboid::default().into(), center, size, color);
    }
}

const DARK: u32 = 0x161b23;
const STRIPE: u32 = 0xe8e8c8;

// Only rigid accessories use procedural geometry. Everything underneath
// including fingers, clothing and footwear deforms as a single skin.
pub(super) fn geometry(bone: Bone, role: Role) -> Mesh {
    let mut p = Part::default();
    let customer = matches!(role, Role::Customer(_));
    match bone {
        Bone::Cable => {
            for (r, dz, offset) in [
                (0.147, 0., 0.),
                (0.155, 0.031, 0.003),
                (0.161, 0.062, -0.004),
                (0.149, 0.091, 0.002),
            ] {
                let mut coil = Torus::new(r - 0.014, r + 0.014)
                    .mesh()
                    .major_resolution(44)
                    .minor_resolution(11)
                    .build();
                coil.rotate_by(Quat::from_rotation_x(TAU * 0.25));
                p.add(coil, [offset, 0.016, -dz], [1., 1.09, 1.], DARK);
            }
            for y in [0.183, -0.15] {
                p.case([0., y, -0.018], [0.046, 0.054, 0.187], 0.009, 0x99592a);
                p.case([0., y, -0.113], [0.05, 0.035, 0.014], 0.004, 0x4c4841);
                p.block([0., y + 0.001, -0.121], [0.031, 0.014, 0.004], DARK);
            }
        }
        Bone::Visor => p.shield(false),
        Bone::Helmet => {
            let shell = match role {
                Role::Rider(_, look) => {
                    [0x264262, 0xa33530, 0xdb6927, 0x247575, 0xe9bc53, 0x8a3f29]
                        [(look - super::cast::BIKE) as usize]
                }
                _ => unreachable!("helmets are worn by riders"),
            };
            let profile = [
                (-0.028, 0.114, 0.149, 0.074),
                (-0.018, 0.123, 0.161, 0.082),
                (0.008, 0.127, 0.17, 0.092),
                (0.042, 0.13, 0.178, 0.095),
                (0.072, 0.134, 0.179, 0.094),
                (0.092, 0.135, 0.168, 0.092),
                (0.145, 0.137, 0.164, 0.084),
                (0.202, 0.134, 0.155, 0.076),
                (0.21, 0.134, 0.163, 0.076),
                (0.217, 0.132, 0.161, 0.076),
                (0.239, 0.123, 0.14, 0.073),
                (0.255, 0.111, 0.125, 0.073),
                (0.271, 0.095, 0.11, 0.073),
                (0.286, 0.073, 0.083, 0.073),
                (0.298, 0.043, 0.051, 0.073),
                (0.301, 0.017, 0.021, 0.073),
            ];
            p.cut(&profile, shell);
            p.shield(true);
            // Padded neck roll, rim tape, visor pivots, brow vents and chin slots.
            p.cut(
                &[
                    (-0.086, 0.078, 0.079, 0.032),
                    (-0.069, 0.088, 0.095, 0.037),
                    (-0.044, 0.105, 0.134, 0.069),
                    (-0.033, 0.117, 0.151, 0.077),
                    (-0.024, 0.12, 0.156, 0.077),
                ],
                DARK,
            );
            p.cut(
                &[(-0.024, 0.119, 0.155, 0.078), (-0.012, 0.126, 0.166, 0.086)],
                STRIPE,
            );
            for sign in [-1., 1.] {
                p.hinge([sign * 0.145, 0.154, 0.099], 0.038, DARK);
                p.hinge([sign * 0.15, 0.154, 0.099], 0.028, 0x8d9395);
                p.hinge([sign * 0.153, 0.154, 0.099], 0.019, 0x33414b);
                p.hinge([sign * 0.157, 0.154, 0.099], 0.007, STRIPE);
                for h in [0.225, 0.237] {
                    p.trim(&profile, sign * 0.535, 0.172, [h, h + 0.007], 0.004, DARK);
                }
                for h in [0.184, 0.198] {
                    p.trim(&profile, sign * 2.78, 0.244, [h, h + 0.009], 0.004, DARK);
                }
                p.trim(
                    &profile,
                    sign * 2.27,
                    0.632,
                    [0.046, 0.057],
                    0.0017,
                    0xb3bfc8,
                );
                p.trim(&profile, sign * 2.37, 0.54, [0.034, 0.04], 0.0017, 0x657a8d);
            }
            p.trim(&profile, TAU * 0.5, 1.48, [0.213, 0.218], 0.0016, 0x9aabba);
            p.trim(&profile, TAU * 0.5, 0.16, [0.025, 0.052], 0.0018, 0xadbcc4);
            for (y, w) in [(0.027, 0.237), (0.041, 0.289), (0.055, 0.341)] {
                p.trim(&profile, 0., w, [y, y + 0.009], 0.003, DARK);
            }
        }
        Bone::Prop => {
            if matches!(role, Role::Technician(_)) {
                p.meter();
            } else if matches!(role, Role::Hacker(_)) || role.phone() {
                p.mobile(customer);
            } else {
                // Tapered paper cup, corrugated sleeve and rolled snap-on lid.
                p.cut(
                    &[
                        (-0.072, 0.031, 0.031, 0.),
                        (-0.069, 0.034, 0.034, 0.),
                        (0.069, 0.047, 0.047, 0.),
                    ],
                    STRIPE,
                );
                p.cut(
                    &[(-0.048, 0.038, 0.038, 0.), (0.029, 0.0455, 0.0455, 0.)],
                    0xb16b44,
                );
                for h in [-0.04, 0.02] {
                    let r = 0.0435 + 0.097 * h;
                    p.cut(&[(h, r, r, 0.), (h + 0.002, r, r, 0.)], 0x703e2d);
                }
                p.cut(
                    &[
                        (0.066, 0.048, 0.048, 0.),
                        (0.069, 0.05, 0.05, 0.),
                        (0.074, 0.05, 0.05, 0.),
                        (0.076, 0.046, 0.046, 0.),
                        (0.085, 0.044, 0.044, 0.),
                        (0.087, 0.042, 0.042, 0.),
                        (0.087, 0.036, 0.036, 0.),
                        (0.082, 0.033, 0.033, 0.),
                    ],
                    DARK,
                );
            }
        }
    }
    p.0.unwrap()
}
