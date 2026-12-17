//! Project the mill finish in the coordinate system of each moving
//! component. Dirt stays on the tyre, bed or link as it articulates.
//! Kept out of the normal mesh builder to avoid extra attributes on cars.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::live::traffic::special) enum Exposure {
    Body,
    Tyre(f32),
    Crawler,
    Stone,
}

impl Kit {
    pub(in crate::live::traffic::special) fn weather(mut self, wear: Exposure) -> Self {
        for slot in [0, 1, 3] {
            let s = &mut self.0[slot];
            if s.points.is_empty() {
                continue;
            }
            let clay = vec3(0.286, 0.101, 0.034);
            let scale = match wear {
                Exposure::Tyre(_) => 1.016,
                Exposure::Crawler => 0.94,
                Exposure::Stone => 1.253,
                Exposure::Body => 2.641,
            };
            s.uv.reserve(s.points.len());
            if !cfg!(target_arch = "wasm32") {
                s.tangents.reserve(s.points.len());
            }
            for ((&pos, &normal), colour) in s.points.iter().zip(&s.normals).zip(&mut s.colors) {
                let p = Vec3::from_array(pos);
                let n = Vec3::from_array(normal);
                let (u, v) = if n.y.abs() >= n.x.abs().max(n.z.abs()) {
                    (Vec3::X, Vec3::Z)
                } else if n.x.abs() >= n.z.abs() {
                    (Vec3::Z, Vec3::NEG_Y)
                } else {
                    (Vec3::X, Vec3::NEG_Y)
                };
                s.uv.push([p.dot(u) / scale, p.dot(v) / scale]);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // The tangent is a line of constant v in the triangle.
                    let handed = n.cross(u).dot(v).signum();
                    let tangent = v.cross(n).normalize_or_zero() * handed;
                    s.tangents.push(tangent.extend(handed).to_array());
                }
                let mut rgb = Vec4::from_array(*colour).truncate();
                let ridge = (p.x * 13.11 + p.z * 6.353 + p.y * 8.27).sin();
                let fleck = (p.y * 43.52 + p.z * 66.35 - p.x * 11.3).cos();
                match wear {
                    Exposure::Tyre(r) => {
                        let radius = p.yz().length() / r;
                        let shoulder = ((radius - 0.471) * 2.49).clamp(0., 1.);
                        let crumb = (0.296 + 0.326 * ridge + 0.284 * fleck).clamp(0., 1.);
                        let coat = if slot == 0 { 0.623 } else { 0.192 };
                        let clay = clay * (0.69 + 0.22 * ridge + 0.17 * fleck);
                        rgb = rgb.lerp(clay, coat * (0.08 + 0.92 * shoulder) * crumb);
                    }
                    Exposure::Body => {
                        // Powder settles on horizontal ledges and gathers
                        // along the lower skirts. Leave polished rams bright.
                        let grime = (0.07 + 0.111 * ridge + 0.09 * fleck).max(0.);
                        let low = (1. - p.y.abs() * 0.576).clamp(0., 1.);
                        let dust = low * 0.67 + n.y.max(0.) * 0.424;
                        let metallic = if slot == 1 && rgb.x > 0.51 { 0.17 } else { 1. };
                        rgb = rgb.lerp(clay, grime * dust * metallic);
                        rgb *= 1.052 - 0.21 * (-n.y).max(0.) - 0.08 * low;
                    }
                    Exposure::Crawler => {
                        rgb = rgb.lerp(clay, (0.281 + 0.137 * ridge + 0.16 * fleck).max(0.));
                    }
                    Exposure::Stone => {
                        rgb *= 1.27 + 0.059 * ridge + 0.11 * fleck;
                    }
                }
                *colour = rgb.extend(1.).to_array();
            }
        }
        if matches!(wear, Exposure::Stone) {
            self.0.swap(INK.0, LIVERY.0);
        }
        self
    }
}

impl Kit {
    pub(in crate::live::traffic::special) fn stencil(
        &mut self,
        text: &str,
        at: Vec3,
        size: Vec2,
        angle: Quat,
        (slot, tint): Finish,
    ) {
        let mut b = crate::live::scenery::Block::default();
        crate::live::terrain::decal(&mut b, text, at, size, angle, tint);
        let Some(mesh) = b.paint.0 else {
            return;
        };
        let surface = &mut self.0[slot];
        let base = surface.points.len() as u32;
        let triangles = mesh.indices().expect("depot type").iter();
        surface.triangles.extend(triangles.map(|i| base + i as u32));
        let directions = |att| mesh.attribute(att).unwrap().as_float3().unwrap();
        surface
            .points
            .extend_from_slice(directions(Mesh::ATTRIBUTE_POSITION));
        surface
            .normals
            .extend_from_slice(directions(Mesh::ATTRIBUTE_NORMAL));
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            unreachable!()
        };
        surface.colors.extend_from_slice(colors);
    }
}
