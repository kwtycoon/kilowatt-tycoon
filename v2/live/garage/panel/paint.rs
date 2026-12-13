//! Use the same vertex-colour batcher as the street. Only independent moving parts
//! and surface finishes need separate draws. Label UVs come from tools/panel.mjs.
use super::*;
use crate::live::charger::finish::{coated, grain};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
};

pub(super) struct Finish([Handle<StandardMaterial>; 4]);

impl Finish {
    pub(super) fn new(materials: &mut Assets<StandardMaterial>, server: &AssetServer) -> Self {
        let surface = |roughness, metal| coated(server, lot::finish(0xffffff, roughness, metal));
        Self([
            materials.add(surface(0.70, 0.12)),
            materials.add(surface(0.46, 0.76)),
            materials.add(StandardMaterial {
                base_color_texture: Some(server.load("kw://v2/art/charger/panel.png")),
                perceptual_roughness: 0.52,
                ..default()
            }),
            materials.add(StandardMaterial {
                unlit: true,
                ..default()
            }),
        ])
    }

    /// Keep the portable LCD readable in both direct sun and night scenes.
    /// Only its digits and unit symbols use this copy of the label material.
    pub(super) fn backlit(&self, materials: &mut Assets<StandardMaterial>) -> Self {
        let mut surfaces = self.0.clone();
        let mut screen = materials.get(&surfaces[2]).expect("label sheet").clone();
        screen.unlit = true;
        surfaces[2] = materials.add(screen);
        Self(surfaces)
    }
}

/// Share the same GPU buffers between all the moving breakers. Visibility
/// and rotation remain per entity, including on the largest board.
pub(super) struct Hardware(Vec<(Handle<Mesh>, Handle<StandardMaterial>)>);

impl Hardware {
    pub fn door(self, parent: &mut ChildSpawnerCommands, model: usize) {
        for (mesh, surface) in self.0 {
            parent.spawn((
                Name::new("Charging disconnect reference"),
                Mesh3d(mesh),
                MeshMaterial3d(surface),
                crate::live::charger::garage::Segment::door_label(model),
                Pickable::IGNORE,
                bevy::light::NotShadowCaster,
            ));
        }
    }

    pub fn draw(&self, parent: &mut ChildSpawnerCommands, motion: Movement) {
        for (mesh, surface) in &self.0 {
            parent.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(surface.clone()),
                motion,
                Visibility::Hidden,
            ));
        }
    }
}

#[derive(Default)]
pub(super) struct Layers {
    pub enamel: Batch,
    pub steel: Batch,
    pub ink: Batch,
    pub lit: Batch,
}

impl Layers {
    /// Bake static breaker housings and their legends into one mesh per
    /// finish. The animated levers use identical placement transforms.
    pub fn append(&mut self, other: Self, at: Transform) {
        for (dest, src) in [
            (&mut self.enamel, other.enamel),
            (&mut self.steel, other.steel),
            (&mut self.ink, other.ink),
            (&mut self.lit, other.lit),
        ] {
            if let Some(mut mesh) = src.0 {
                mesh.transform_by(at);
                if let Some(batch) = &mut dest.0 {
                    batch.merge(&mesh).expect("panel surfaces");
                } else {
                    dest.0 = Some(mesh);
                }
            }
        }
    }

    // Project after merging the fixed parts. A continuous finish across the
    // sheet avoids stamping the same scratches beside every number.
    pub fn hardware(self, meshes: &mut Assets<Mesh>, finish: &Finish) -> Hardware {
        let mut parts = Vec::with_capacity(4);
        for (index, batch) in [self.enamel, self.steel, self.ink, self.lit]
            .into_iter()
            .enumerate()
        {
            let Some(mut mesh) = batch.0 else { continue };
            if index <= 1 {
                grain(&mut mesh, index == 1);
            }
            parts.push((meshes.add(mesh), finish.0[index].clone()));
        }
        Hardware(parts)
    }

    pub fn draw(
        self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        finish: &Finish,
        movement: Option<Movement>,
    ) {
        for (mesh, surface) in self.hardware(meshes, finish).0 {
            let mut child = parent.spawn((Mesh3d(mesh), MeshMaterial3d(surface)));
            if let Some(part) = movement {
                child.insert((part, Visibility::Hidden));
            }
        }
    }
}

pub(super) trait Trim {
    fn plate(&mut self, pos: Vec3, size: Vec3, edge: f32, rgb: u32);
    fn screw(&mut self, pos: Vec3, radius: f32);
    fn tube(&mut self, points: &[Vec3], radius: f32, rgb: u32);
    fn disc(&mut self, pos: Vec3, radius: f32, depth: f32, rgb: u32);
    fn label(&mut self, pos: Vec3, size: Vec2, back: bool, rect: [usize; 4]);
    fn number(&mut self, pos: Vec3, width: f32, back: bool, value: usize);
}

impl Trim for Batch {
    fn plate(&mut self, pos: Vec3, size: Vec3, edge: f32, rgb: u32) {
        self.add(bevel(size, edge), pos, Vec3::ONE, Quat::IDENTITY, rgb);
    }

    // Transport a ring along the centreline. Smooth normals continue
    // through the bends, without caps touching at every join.
    fn tube(&mut self, points: &[Vec3], radius: f32, rgb: u32) {
        const N: usize = 12;
        let mut xyz = Vec::with_capacity(points.len() * N);
        let mut normals = Vec::with_capacity(points.len() * N);
        let mut indices = Vec::with_capacity((points.len() - 1) * 6 * N);
        let mut up = Vec3::Z;
        for (i, &at) in points.iter().enumerate() {
            let axis =
                (points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)]).normalize();
            let side = axis.cross(up).normalize_or(axis.any_orthonormal_vector());
            up = side.cross(axis);
            for j in 0..N {
                let (sin, cos) = (std::f32::consts::TAU * j as f32 / N as f32).sin_cos();
                let n = up * cos + side * sin;
                xyz.push((at + n * radius).to_array());
                normals.push(n.to_array());
                if i == 0 {
                    continue;
                }
                let a = ((i - 1) * N + j) as u32;
                let b = ((i - 1) * N + (j + 1) % N) as u32;
                let c = a + N as u32;
                let d = b + N as u32;
                indices.extend_from_slice(&[a, b, c, c, b, d]);
            }
        }
        let pipe = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, xyz)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.; 2]; points.len() * N])
        .with_inserted_indices(Indices::U32(indices));
        self.add(pipe, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, rgb);
    }
    fn screw(&mut self, pos: Vec3, radius: f32) {
        self.disc(pos, radius, radius * 0.38, 0x858880);
        for (r, z, colour) in [(0.76, 0.31, 0xdfddd0), (0.36, 0.44, 0x373938)] {
            self.add(
                Cylinder::new(radius * r, radius * 0.26)
                    .mesh()
                    .resolution(6)
                    .build(),
                pos + Vec3::Z * (z * radius),
                Vec3::ONE,
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                colour,
            );
        }
    }

    fn disc(&mut self, pos: Vec3, radius: f32, depth: f32, rgb: u32) {
        self.add(
            Cylinder::new(radius, depth).mesh().resolution(24).build(),
            pos,
            Vec3::ONE,
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            rgb,
        );
    }

    fn label(&mut self, pos: Vec3, size: Vec2, back: bool, [x, y, w, h]: [usize; 4]) {
        debug_assert!(
            x + w <= 2048 && y + h <= 3072,
            "label outside panel atlas: {x} {y} {w} {h}"
        );
        let mut mesh = Mesh::from(Rectangle::new(size.x, size.y));
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        else {
            unreachable!()
        };
        for [u, v] in uv {
            *u = (x as f32 + 0.5 + *u * (w as f32 - 1.)) / 2048.;
            *v = (y as f32 + 0.5 + *v * (h as f32 - 1.)) / 3072.;
        }
        let turn = if back {
            Quat::from_rotation_y(std::f32::consts::PI)
        } else {
            Quat::IDENTITY
        };
        self.add(mesh, pos, Vec3::ONE, turn, 0xffffff);
    }

    fn number(&mut self, pos: Vec3, width: f32, back: bool, value: usize) {
        let digits = format!("{value:02}");
        let w = width / digits.len() as f32;
        for (j, digit) in digits.bytes().enumerate() {
            let offset = w * (j as f32 + 0.5) - width * 0.5;
            let p = pos + Vec3::X * if back { -offset } else { offset };
            self.label(
                p,
                vec2(w, (width * 0.67).min(2. * w)),
                back,
                [96 * (digit - b'0') as usize, 256, 96, 128],
            );
        }
    }
}

// Project a four-by-four face grid onto a smaller solid box and use the
// displacement from that box as the rounding normal. Matching positions
// and normals on the six seams let light travel around a folded edge.
pub(super) fn bevel(size: Vec3, edge: f32) -> Mesh {
    let half = size * 0.5;
    let radius = edge.min(half.min_element() * 0.99);
    let core = half - Vec3::splat(radius);
    let mut vertices = Vec::with_capacity(96);
    let mut normals = Vec::with_capacity(96);
    let mut indices = Vec::with_capacity(324);
    for (i, j, k) in [
        (0, 1, 2),
        (1, 2, 0),
        (2, 0, 1),
        (1, 0, 2),
        (2, 1, 0),
        (0, 2, 1),
    ] {
        let base = vertices.len() as u32;
        let axis = Vec3::AXES[i].cross(Vec3::AXES[j]);
        for v in [-half[j], -core[j], core[j], half[j]] {
            for u in [-half[i], -core[i], core[i], half[i]] {
                let p = axis * half[k] + Vec3::AXES[i] * u + Vec3::AXES[j] * v;
                let nearest = p.clamp(-core, core);
                let normal = (p - nearest).normalize();
                vertices.push((nearest + radius * normal).to_array());
                normals.push(normal.to_array());
            }
        }
        for j in 0..3 {
            for i in 0..3 {
                let a = base + 4 * j + i;
                indices.extend_from_slice(&[a, a + 1, a + 5, a, a + 5, a + 4]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; 96])
    .with_inserted_indices(Indices::U32(indices))
}
