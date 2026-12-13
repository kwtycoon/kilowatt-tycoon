//! Warp motion with two pinned endpoints. The hull fittings follow the
//! boat's buoyancy. The short loops on the fascia and deck stay on shore.
use super::*;
use bevy::mesh::VertexAttributeValues;

pub(super) struct Warps(Vec<Vec4>);

impl Warps {
    pub fn new(vertices: &[[f32; 3]]) -> Self {
        // The end loops are rigid, so the slack is taken up in the span
        // between them. All three strands bend through the same field.
        Self(
            vertices
                .iter()
                .map(|&v| {
                    let p = Vec3::from_array(v);
                    let (a, b) = if p.z < 0. {
                        (0.692, 1.092)
                    } else {
                        (0.978, 1.355)
                    };
                    let t = ((p.x - a) / (b - a)).clamp(0., 1.);
                    p.extend(t * t * (3. - 2. * t))
                })
                .collect(),
        )
    }
    fn deform(&self, positions: &mut [[f32; 3]], flat: Transform, body: Transform) {
        let inv = body.rotation.inverse();
        let correction = inv * flat.rotation;
        let offset = inv * (flat.translation - body.translation);
        for (v, src) in positions.iter_mut().zip(&self.0) {
            let p = src.truncate();
            *v = p.lerp(correction * p + offset, src.w).to_array();
        }
    }
}

impl Library {
    pub(super) fn tension(
        &self,
        meshes: &mut Assets<Mesh>,
        handle: &mut Mesh3d,
        flat: Transform,
        body: Transform,
    ) {
        if handle.0 == self.mesh[LINE.0] {
            let Some(source) = meshes.get(&handle.0) else {
                return;
            };
            handle.0 = meshes.add(source.clone());
        }
        if let Some(mut mesh) = meshes.get_mut(&handle.0)
            && let Some(VertexAttributeValues::Float32x3(v)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            self.warps.deform(v, flat, body);
        }
    }
}

#[cfg(test)]
#[test]
fn rope_eyes_lock_to_quay_and_fairleads_follow_hull() {
    let yard = runabout();
    let vertices = &yard.0[LINE.0].points;
    let warps = Warps::new(vertices);
    let flat = Transform::from_xyz(18., 0., -14.).with_rotation(Quat::from_rotation_y(PI));
    let mut body = flat;
    body.translation.y += 0.017;
    body.rotation *= Quat::from_rotation_z(-0.0043);
    let mut moved = vertices.clone();
    warps.deform(&mut moved, flat, body);
    for (a, b) in vertices.iter().zip(moved) {
        let p = Vec3::from_array(*a);
        let q = Vec3::from_array(b);
        if p.x > 1.394 || (p.z < 0. && p.x > 1.104) {
            assert!(body.transform_point(q).distance(flat.transform_point(p)) < 0.00001);
        }
        if p.x < 0.676 || (p.z > 0. && p.x < 0.955) {
            assert_eq!(p, q);
        }
    }
}
