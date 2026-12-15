//! Use the same vertex-colour batcher as the street. Only independent moving parts
//! and surface finishes need separate draws. Label UVs come from tools/panel.mjs.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
};

pub(super) struct Finish([Handle<StandardMaterial>; 4]);

impl Finish {
    pub(super) fn new(materials: &mut Assets<StandardMaterial>, server: &AssetServer) -> Self {
        Self([
            materials.add(lot::finish(0xffffff, 0.46, 0.13)),
            materials.add(lot::finish(0xffffff, 0.30, 0.72)),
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
}

#[derive(Default)]
pub(super) struct Layers {
    pub enamel: Batch,
    pub steel: Batch,
    pub ink: Batch,
    pub lit: Batch,
}

impl Layers {
    pub fn draw(
        self,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
        finish: &Finish,
        movement: Option<Movement>,
    ) {
        for (batch, surface) in [self.enamel, self.steel, self.ink, self.lit]
            .into_iter()
            .zip(&finish.0)
        {
            if let Some(mesh) = batch.0 {
                let mut child =
                    parent.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(surface.clone())));
                if let Some(part) = movement {
                    child.insert((part, Visibility::Hidden));
                }
            }
        }
    }
}

pub(super) trait Trim {
    fn plate(&mut self, pos: Vec3, size: Vec3, edge: f32, rgb: u32);
    fn screw(&mut self, pos: Vec3, radius: f32);
    fn disc(&mut self, pos: Vec3, radius: f32, depth: f32, rgb: u32);
    fn label(&mut self, pos: Vec3, size: Vec2, back: bool, rect: [usize; 4]);
    fn number(&mut self, pos: Vec3, width: f32, back: bool, value: usize);
}

impl Trim for Batch {
    fn plate(&mut self, pos: Vec3, size: Vec3, edge: f32, rgb: u32) {
        self.add(bevel(size, edge), pos, Vec3::ONE, Quat::IDENTITY, rgb);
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
        let mut mesh = Mesh::from(Rectangle::new(size.x, size.y));
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        else {
            unreachable!()
        };
        for [u, v] in uv {
            *u = (x as f32 + 0.5 + *u * (w as f32 - 1.)) / 2048.;
            *v = (y as f32 + 0.5 + *v * (h as f32 - 1.)) / 1024.;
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
