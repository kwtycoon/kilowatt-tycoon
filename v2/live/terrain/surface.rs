//! Coloured quad batches for terrain, with planar texture projection and
//! optional smoothing across identical positions on adjacent faces.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Surface {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

pub(super) fn linear(tint: u32) -> Vec3 {
    let c = lot::color(tint).to_linear();
    vec3(c.red, c.green, c.blue)
}

impl Surface {
    pub(super) fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub(super) fn quad(&mut self, points: [Vec3; 4], shades: [Vec3; 4]) {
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

    pub(super) fn mesh(self, metres: f32) -> Mesh {
        self.blended(metres, 0.)
    }

    // A midpoint across adjacent fracture normals removes the mirrored
    // facets at a shared vertex. Keep the UV projection of the original
    // face so an overhang never stretches the mineral texture vertically.
    pub(super) fn blended(mut self, metres: f32, weight: f32) -> Mesh {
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
            mesh.generate_tangents().expect("terrain UV");
        }
        mesh
    }
}
